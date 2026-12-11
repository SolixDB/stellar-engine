use std::time::{Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use stellar_engine::clickhouse::Client;
use stellar_engine::{
    BATCH_LEDGERS, ClickHouseSink, DataLake, PUBNET_PASSPHRASE, PUBNET_URL, Rows, Sink,
    ingest_follow, ingest_range,
};

struct Progress<'a> {
    sink: ClickHouseSink,
    lake: &'a DataLake,
    began: Instant,
    ledgers: usize,
}

impl Sink for Progress<'_> {
    async fn start(&mut self) -> stellar_engine::Result<Option<u32>> {
        let done = self.sink.start().await?;
        match done {
            Some(done) => println!("clickhouse holds up to {done}"),
            None => println!("clickhouse is empty"),
        }
        Ok(done)
    }

    async fn write(&mut self, rows: &Rows, up_to: u32) -> stellar_engine::Result<()> {
        self.sink.write(rows, up_to).await?;
        self.ledgers += rows.ledger_count();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let closed = rows.ledgers.last().map_or(0, |l| u64::from(l.close_time));
        println!(
            "{up_to:>10}  {:>4} ledgers  {:>6} txs  {:>7} events  {:>7.1} ledgers/sec  {:>8}s old  {} retries",
            rows.ledger_count(),
            rows.transactions.len(),
            rows.events.len(),
            self.ledgers as f64 / self.began.elapsed().as_secs_f64(),
            now.saturating_sub(closed),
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
    let sink = ClickHouseSink::connect(Client::default().with_url(&url), &database).await?;
    println!("writing to {url}, database {database}");
    let mut progress = Progress {
        sink,
        lake: &lake,
        began: Instant::now(),
        ledgers: 0,
    };

    let run = async {
        match args.first().map(String::as_str) {
            Some("range") => {
                let start = number(1)?.context(usage)?;
                let end = number(2)?.context(usage)?;
                let concurrency = number(3)?.unwrap_or(64) as usize;
                let batch = number(4)?.map_or(BATCH_LEDGERS, |b| b as usize);
                ingest_range(&lake, &mut progress, start..=end, concurrency, batch).await?;
                println!("done");
            }
            Some("follow") => {
                let start = number(1)?.context(usage)?;
                let concurrency = number(2)?.unwrap_or(64) as usize;
                let batch = number(3)?.map_or(BATCH_LEDGERS, |b| b as usize);
                ingest_follow(&lake, &mut progress, start, concurrency, batch).await?;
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
