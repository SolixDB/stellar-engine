use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use stellar_engine::{
    DataLake, PUBNET_PASSPHRASE, PUBNET_URL, checkpoint, extract_ledger, follow, transaction_count,
};

const CHECKPOINT: &str = "follow.checkpoint";
const STATUS_INTERVAL: Duration = Duration::from_secs(5);

#[tokio::main]
async fn main() -> Result<()> {
    let usage = "usage: follow <start> [concurrency]";
    let mut args = std::env::args().skip(1);
    let start: u32 = args.next().context(usage)?.parse()?;
    let concurrency: usize = args.next().map(|c| c.parse()).transpose()?.unwrap_or(64);

    let path = Path::new(CHECKPOINT);
    let first = match checkpoint::load(path)? {
        Some(done) => {
            println!("{CHECKPOINT} holds {done}");
            done.saturating_add(1)
        }
        None => start,
    };
    println!("following from {first}, {concurrency} downloads while catching up");

    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE).await?;

    let mut window = (Instant::now(), 0u32);
    let run = follow(&lake, start, concurrency, path, async |meta| {
        let ledger = extract_ledger(&meta);
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        println!(
            "{:>10}  {:>5} txs  {:>6}s old",
            ledger.sequence,
            transaction_count(&meta),
            now.saturating_sub(ledger.close_time),
        );
        window.1 += 1;
        if window.0.elapsed() >= STATUS_INTERVAL {
            println!(
                "    status  {:.1} ledgers/sec  {} retries",
                window.1 as f64 / window.0.elapsed().as_secs_f64(),
                lake.stats().retries,
            );
            window = (Instant::now(), 0);
        }
        Ok::<_, anyhow::Error>(())
    });
    tokio::select! {
        result = run => result,
        _ = tokio::signal::ctrl_c() => {
            println!("\nstopped, progress saved to {CHECKPOINT}");
            Ok(())
        }
    }
}
