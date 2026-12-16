//! Numbers the archive format spec needs: bytes per ledger, close time,
//! fee-bump share, and account index size (distinct accounts, postings, hottest account).

use std::collections::{BTreeMap, HashMap};

use anyhow::{Context, Result, ensure};
use futures_util::{StreamExt, TryStreamExt, stream};
use stellar_engine::{
    DataLake, PUBNET_PASSPHRASE, PUBNET_URL, Rows, addresses, decode_batch, match_envelopes,
    network_id,
};
use stellar_xdr::TransactionEnvelope;

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let start: u32 = args
        .next()
        .context("usage: measure <ledger> [count] [concurrency]")?
        .parse()?;
    let count: u32 = args.next().map(|c| c.parse()).transpose()?.unwrap_or(1000);
    let concurrency: usize = args.next().map(|c| c.parse()).transpose()?.unwrap_or(64);
    ensure!(count > 0, "count must be at least 1");

    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE).await?;
    ensure!(
        lake.config().ledgers_per_batch == 1,
        "expects 1 ledger per lake object"
    );
    let net = network_id(PUBNET_PASSPHRASE);

    let (mut bytes, mut max_bytes, mut txs, mut fee_bumps, mut address_rows) =
        (0u64, 0u64, 0u64, 0u64, 0u64);
    let (mut first_close, mut last_close) = (None, 0u32);
    // address -> number of ledgers it appears in (= its posting list length)
    let mut postings: HashMap<String, u32> = HashMap::new();
    let mut growth = Vec::new();
    let mut seen = 0u32;

    let mut objects = stream::iter(start..start + count)
        .map(|ledger| lake.fetch_compressed(ledger))
        .buffered(concurrency);
    while let Some(compressed) = objects.try_next().await? {
        let batch = decode_batch(&compressed)?;
        for meta in batch.ledger_close_metas.iter() {
            let mut rows = Rows::default();
            rows.add(meta, net)?;
            let close = rows.ledgers[0].close_time;
            first_close.get_or_insert(close);
            last_close = close;

            txs += rows.transactions.len() as u64;
            fee_bumps += match_envelopes(meta, net)?
                .iter()
                .filter(|e| matches!(e, TransactionEnvelope::TxFeeBump(_)))
                .count() as u64;

            let found = addresses(meta, &rows, net)?;
            address_rows += found.len() as u64;
            let mut in_ledger: Vec<&str> = found.iter().map(|a| a.address.as_str()).collect();
            in_ledger.sort_unstable();
            in_ledger.dedup();
            for address in in_ledger {
                *postings.entry(address.to_string()).or_default() += 1;
            }
            seen += 1;
        }
        bytes += compressed.len() as u64;
        max_bytes = max_bytes.max(compressed.len() as u64);
        if seen.is_multiple_of((count / 4).max(1)) {
            growth.push((seen, postings.len()));
        }
    }
    ensure!(seen == count, "got {seen} ledgers, wanted {count}");

    let n = count as f64;
    let secs = (last_close - first_close.unwrap_or(last_close)) as f64 / (n - 1.0).max(1.0);
    let pairs: u64 = postings.values().map(|&c| c as u64).sum();
    let mut by_kind: BTreeMap<char, usize> = BTreeMap::new();
    for address in postings.keys() {
        *by_kind
            .entry(address.chars().next().unwrap_or('?'))
            .or_default() += 1;
    }
    let mut hottest: Vec<(&String, &u32)> = postings.iter().collect();
    hottest.sort_unstable_by(|a, b| b.1.cmp(a.1));

    println!("ledgers {start}..={}  ({count})", start + count - 1);
    println!(
        "close time        {secs:.2} s/ledger  -> 16000 ledgers = {:.1} h",
        secs * 16000.0 / 3600.0
    );
    println!(
        "compressed        {:.1} KB/ledger avg, {:.1} KB max",
        bytes as f64 / n / 1e3,
        max_bytes as f64 / 1e3
    );
    println!(
        "transactions      {:.1}/ledger, fee-bump {:.2}%",
        txs as f64 / n,
        100.0 * fee_bumps as f64 / txs.max(1) as f64
    );
    println!("address rows      {:.1}/ledger", address_rows as f64 / n);
    println!(
        "distinct accounts {}  by first char {by_kind:?}",
        postings.len()
    );
    println!(
        "(account, ledger) {:.1}/ledger  (account index entries)",
        pairs as f64 / n
    );
    println!("distinct growth   {growth:?}  (ledgers seen, distinct accounts)");
    println!("hottest accounts  (ledgers present of {count}):");
    for (address, ledgers) in hottest.iter().take(5) {
        println!("  {address}  {ledgers}");
    }
    Ok(())
}
