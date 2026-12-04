use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use stellar_engine::{
    DataLake, PUBNET_PASSPHRASE, PUBNET_URL, checkpoint, extract_ledger, follow, transaction_count,
};

const CHECKPOINT: &str = "follow.checkpoint";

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

    follow(&lake, start, concurrency, path, async |meta| {
        let ledger = extract_ledger(&meta);
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        println!(
            "{:>10}  {:>5} txs  {:>6}s old",
            ledger.sequence,
            transaction_count(&meta),
            now.saturating_sub(ledger.close_time),
        );
        Ok::<_, anyhow::Error>(())
    })
    .await
}
