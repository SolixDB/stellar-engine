use std::time::{Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use stellar_engine::clickhouse::Client;
use stellar_engine::{
    AddressIndexPlugin, BATCH_LEDGERS, ClickHousePlugin, DataLake, PUBNET_PASSPHRASE, PUBNET_URL,
    Plugin, Rows, async_trait, ingest_follow, ingest_range, network_id,
};
use stellar_xdr::LedgerCloseMeta;

struct Progress<'a> {
    clickhouse: ClickHousePlugin,
    lake: &'a DataLake,
    began: Instant,
    ledgers: usize,
    batch: Counts,
}

#[derive(Default)]
struct Counts {
    ledgers: usize,
    transactions: usize,
    events: usize,
    closed: u32,
}

#[async_trait]
impl Plugin for Progress<'_> {
    fn name(&self) -> &str {
        self.clickhouse.name()
    }

    async fn start(&mut self) -> stellar_engine::Result<Option<u32>> {
        let done = self.clickhouse.start().await?;
        match done {
            Some(done) => println!("clickhouse holds up to {done}"),
            None => println!("clickhouse is empty"),
        }
        Ok(done)
    }

    fn on_ledger(&mut self, meta: &LedgerCloseMeta, rows: &Rows) -> stellar_engine::Result<()> {
        self.clickhouse.on_ledger(meta, rows)?;
        self.batch.ledgers += rows.ledger_count();
        self.batch.transactions += rows.transactions.len();
        self.batch.events += rows.events.len();
        self.batch.closed = rows.ledgers.last().map_or(0, |l| l.close_time);
        Ok(())
    }

    async fn commit(&mut self, up_to: u32) -> stellar_engine::Result<()> {
        self.clickhouse.commit(up_to).await?;
        let batch = std::mem::take(&mut self.batch);
        self.ledgers += batch.ledgers;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        println!(
            "{up_to:>10}  {:>4} ledgers  {:>6} txs  {:>7} events  {:>7.1} ledgers/sec  {:>8}s old  {} retries",
            batch.ledgers,
            batch.transactions,
            batch.events,
            self.ledgers as f64 / self.began.elapsed().as_secs_f64(),
            now.saturating_sub(u64::from(batch.closed)),
            self.lake.stats().retries,
        );
        Ok(())
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let usage = "usage: ingest range <start> <end> [concurrency] [batch]\n       ingest follow <start> [concurrency] [batch]";
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| -> Result<Option<u32>> {
        args.get(i).map(|a| a.parse().context(usage)).transpose()
    };

    let url = std::env::var("CLICKHOUSE_URL").unwrap_or_else(|_| "http://localhost:8123".into());
    let database = std::env::var("CLICKHOUSE_DATABASE").unwrap_or_else(|_| "stellar".into());
    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE).await?;
    let clickhouse = ClickHousePlugin::connect(Client::default().with_url(&url), &database).await?;
    let mut index = AddressIndexPlugin::connect(
        Client::default().with_url(&url),
        &database,
        network_id(PUBNET_PASSPHRASE),
    )
    .await?;
    println!("writing to {url}, database {database}");
    let mut progress = Progress {
        clickhouse,
        lake: &lake,
        began: Instant::now(),
        ledgers: 0,
        batch: Counts::default(),
    };

    let run = async {
        match args.first().map(String::as_str) {
            Some("range") => {
                let start = number(1)?.context(usage)?;
                let end = number(2)?.context(usage)?;
                let concurrency = number(3)?.unwrap_or(64) as usize;
                let batch = number(4)?.map_or(BATCH_LEDGERS, |b| b as usize);
                ingest_range(
                    &lake,
                    &mut [&mut progress, &mut index],
                    start..=end,
                    concurrency,
                    batch,
                )
                .await?;
                println!("done");
            }
            Some("follow") => {
                let start = number(1)?.context(usage)?;
                let concurrency = number(2)?.unwrap_or(64) as usize;
                let batch = number(3)?.map_or(BATCH_LEDGERS, |b| b as usize);
                ingest_follow(
                    &lake,
                    &mut [&mut progress, &mut index],
                    start,
                    concurrency,
                    batch,
                )
                .await?;
            }
            _ => bail!(usage),
        }
        Ok(())
    };
    tokio::select! {
        result = run => result,
        _ = tokio::signal::ctrl_c() => {
            println!("\nstopped, rerun to continue from the last stored ledger");
            Ok(())
        }
    }
}
