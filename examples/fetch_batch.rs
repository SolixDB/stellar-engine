use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use stellar_engine::{DataLake, PUBNET_URL, decompress, ledger_sequence, parse, transaction_count};

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let start: u32 = args
        .next()
        .context("usage: fetch_batch <ledger> [count]")?
        .parse()?;
    let count: u32 = args.next().map(|c| c.parse()).transpose()?.unwrap_or(1);

    let lake = DataLake::connect(PUBNET_URL).await?;
    let step = lake.config().ledgers_per_batch;

    println!(
        "{:>10}  {:>6}  {:>9}  {:>9}  {:>9}  {:>9}",
        "ledger", "txs", "zst KB", "fetch", "unzstd", "parse"
    );

    let (mut fetch, mut unzstd, mut decode) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
    let (mut ledgers, mut txs) = (0usize, 0usize);

    for ledger in (start..start.saturating_add(count)).step_by(step as usize) {
        let t = Instant::now();
        let compressed = lake.fetch_compressed(ledger).await?;
        let t_fetch = t.elapsed();

        let t = Instant::now();
        let xdr = decompress(&compressed)?;
        let t_unzstd = t.elapsed();

        let t = Instant::now();
        let batch = parse(&xdr)?;
        let t_parse = t.elapsed();

        for meta in batch.ledger_close_metas.iter() {
            println!(
                "{:>10}  {:>6}  {:>9.1}  {:>9.2?}  {:>9.2?}  {:>9.2?}",
                ledger_sequence(meta),
                transaction_count(meta),
                compressed.len() as f64 / 1000.0,
                t_fetch,
                t_unzstd,
                t_parse,
            );
            ledgers += 1;
            txs += transaction_count(meta);
        }

        fetch += t_fetch;
        unzstd += t_unzstd;
        decode += t_parse;
    }

    let rate = |d: Duration| ledgers as f64 / d.as_secs_f64();
    println!();
    println!("{ledgers} ledgers, {txs} txs");
    println!(
        "fetch           {:>9.2?}  {:>8.1} ledgers/sec",
        fetch,
        rate(fetch)
    );
    println!(
        "unzstd + parse  {:>9.2?}  {:>8.1} ledgers/sec",
        unzstd + decode,
        rate(unzstd + decode)
    );
    Ok(())
}
