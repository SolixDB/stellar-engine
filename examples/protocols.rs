use anyhow::{Context, Result};
use stellar_engine::{DataLake, PUBNET_PASSPHRASE, PUBNET_URL, extract_ledger, ledger_sequence};

const SOROBAN_START: u32 = 50457424;

async fn protocol(lake: &DataLake, ledger: u32) -> Result<(u32, u64)> {
    let batch = lake.fetch_batch(ledger).await?;
    let meta = batch
        .ledger_close_metas
        .iter()
        .find(|m| ledger_sequence(m) == ledger)
        .with_context(|| format!("ledger {ledger} missing from its batch"))?;
    let l = extract_ledger(meta);
    Ok((l.protocol_version, l.close_time))
}

#[tokio::main]
async fn main() -> Result<()> {
    let usage = "usage: protocols <end> [start]";
    let mut args = std::env::args().skip(1);
    let end: u32 = args.next().context(usage)?.parse().context(usage)?;
    let start: u32 = args
        .next()
        .map(|a| a.parse())
        .transpose()
        .context(usage)?
        .unwrap_or(SOROBAN_START);

    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE).await?;
    let (end_version, _) = protocol(&lake, end).await?;

    println!("{:>8}  {:>10}  {:>10}", "protocol", "first", "close_time");
    let (mut version, mut time) = protocol(&lake, start).await?;
    let mut first = start;
    loop {
        println!("{version:>8}  {first:>10}  {time:>10}");
        if version >= end_version {
            break;
        }
        let (mut lo, mut hi) = (first, end);
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if protocol(&lake, mid).await?.0 > version {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        first = hi;
        (version, time) = protocol(&lake, first).await?;
    }
    println!("{} fetches", lake.stats().fetches);
    Ok(())
}
