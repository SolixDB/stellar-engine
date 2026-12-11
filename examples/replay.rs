use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use stellar_engine::{
    DataLake, PUBNET_PASSPHRASE, PUBNET_URL, checkpoint, ledger_sequence, replay, transaction_count,
};

const CHECKPOINT: &str = "replay.checkpoint";

#[tokio::main]
async fn main() -> Result<()> {
    let usage = "usage: replay <start> <end> [concurrency]";
    let mut args = std::env::args().skip(1);
    let start: u32 = args.next().context(usage)?.parse()?;
    let end: u32 = args.next().context(usage)?.parse()?;
    let concurrency: usize = args.next().map(|c| c.parse()).transpose()?.unwrap_or(64);
    ensure!(start <= end, "start must be at most end");

    let path = Path::new(CHECKPOINT);
    let first = match checkpoint::load(path)? {
        Some(done) => {
            println!("{CHECKPOINT} holds {done}");
            start.max(done.saturating_add(1))
        }
        None => start,
    };
    if first > end {
        println!("nothing to do: delete {CHECKPOINT} to start over");
        return Ok(());
    }
    let total = end - first + 1;
    println!("replaying {first}..={end}, {total} ledgers, {concurrency} downloads at once");

    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE).await?;
    let began = Instant::now();
    let mut printed = began;
    let (mut ledgers, mut txs) = (0u32, 0usize);
    let rate = |ledgers: u32| ledgers as f64 / began.elapsed().as_secs_f64();

    let run = replay(&lake, start..=end, concurrency, path, async |meta| {
        ledgers += 1;
        txs += transaction_count(&meta);
        if printed.elapsed() >= Duration::from_secs(1) || ledgers == total {
            printed = Instant::now();
            println!(
                "{:>10}  {ledgers:>7}/{total}  {:>8.1} ledgers/sec  {:>3} retries",
                ledger_sequence(&meta),
                rate(ledgers),
                lake.stats().retries,
            );
        }
        Ok::<_, anyhow::Error>(())
    });
    tokio::select! {
        result = run => result?,
        _ = tokio::signal::ctrl_c() => println!("\nstopped, progress saved to {CHECKPOINT}"),
    }

    println!();
    println!(
        "{ledgers} ledgers, {txs} txs in {:.2?}, {:.1} ledgers/sec, {} retries",
        began.elapsed(),
        rate(ledgers),
        lake.stats().retries,
    );
    Ok(())
}
