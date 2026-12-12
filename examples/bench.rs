use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use clickhouse::Row;
use clickhouse::sql::Identifier;
use futures_util::{StreamExt, TryStreamExt, stream};
use serde::Deserialize;
use stellar_engine::clickhouse::Client;
use stellar_engine::{
    BATCH_LEDGERS, ClickHousePlugin, DataLake, PUBNET_PASSPHRASE, PUBNET_URL, Plugin, Rows,
    batch_range, decode_xdr, decompress, ledger_sequence, network_id,
};
use stellar_xdr::LedgerCloseMetaBatch;

const DATABASE: &str = "stellar_bench";
const PROGRESS_EVERY: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Fetched {
    download: Duration,
    decompress: Duration,
    decode: Duration,
}

struct Bench {
    began: Instant,
    printed: Instant,
    fetched: Fetched,
    wait: Duration,
    extract: Duration,
    insert: Duration,
    ledgers: u64,
    transactions: u64,
    operations: u64,
    events: u64,
    last: u32,
}

#[derive(Row, Deserialize)]
struct Part {
    table: String,
    rows: u64,
    compressed: u64,
    uncompressed: u64,
}

async fn fetch(lake: &DataLake, ledger: u32) -> Result<(LedgerCloseMetaBatch, Fetched)> {
    let began = Instant::now();
    let compressed = lake.fetch_compressed(ledger).await?;
    let download = began.elapsed();
    let (batch, decompress, decode) =
        tokio::task::spawn_blocking(move || -> stellar_engine::Result<_> {
            let began = Instant::now();
            let xdr = decompress(&compressed)?;
            let decompressed = began.elapsed();
            let began = Instant::now();
            let batch = decode_xdr(&xdr)?;
            Ok((batch, decompressed, began.elapsed()))
        })
        .await??;
    Ok((
        batch,
        Fetched {
            download,
            decompress,
            decode,
        },
    ))
}

impl Bench {
    fn new() -> Self {
        Self {
            began: Instant::now(),
            printed: Instant::now(),
            fetched: Fetched::default(),
            wait: Duration::ZERO,
            extract: Duration::ZERO,
            insert: Duration::ZERO,
            ledgers: 0,
            transactions: 0,
            operations: 0,
            events: 0,
            last: 0,
        }
    }

    fn rate(&self) -> f64 {
        self.ledgers as f64 / self.began.elapsed().as_secs_f64()
    }

    async fn commit(&mut self, plugin: &mut ClickHousePlugin, pending: &mut u64) -> Result<()> {
        if *pending == 0 {
            return Ok(());
        }
        let began = Instant::now();
        plugin.commit(self.last).await?;
        self.insert += began.elapsed();
        self.ledgers += *pending;
        *pending = 0;
        if self.printed.elapsed() >= PROGRESS_EVERY {
            self.printed = Instant::now();
            println!(
                "{:>10}  {:>8} ledgers  {:>6.1} ledgers/sec",
                self.last,
                self.ledgers,
                self.rate()
            );
        }
        Ok(())
    }

    async fn run(
        &mut self,
        lake: &DataLake,
        plugin: &mut ClickHousePlugin,
        start: u32,
        end: u32,
        concurrency: usize,
        batch_ledgers: usize,
    ) -> Result<()> {
        let network = network_id(PUBNET_PASSPHRASE);
        let first = batch_range(lake.config(), start).0;
        let step = lake.config().ledgers_per_batch as usize;
        let mut files = stream::iter((first..=end).step_by(step))
            .map(|ledger| fetch(lake, ledger))
            .buffered(concurrency.max(1));
        let mut pending = 0;
        loop {
            let began = Instant::now();
            let Some((batch, fetched)) = files.try_next().await? else {
                break;
            };
            self.wait += began.elapsed();
            self.fetched.download += fetched.download;
            self.fetched.decompress += fetched.decompress;
            self.fetched.decode += fetched.decode;
            for meta in batch.ledger_close_metas.into_vec() {
                let seq = ledger_sequence(&meta);
                if seq < start || seq > end {
                    continue;
                }
                let began = Instant::now();
                let mut rows = Rows::default();
                rows.add(&meta, network)?;
                plugin.on_ledger(&meta, &rows)?;
                self.extract += began.elapsed();
                self.transactions += rows.transactions.len() as u64;
                self.operations += rows.operations.len() as u64;
                self.events += rows.events.len() as u64;
                self.last = seq;
                pending += 1;
                if pending >= batch_ledgers as u64 {
                    self.commit(plugin, &mut pending).await?;
                }
            }
        }
        self.commit(plugin, &mut pending).await
    }

    fn report(&self, bytes: u64, retries: u64, parts: &[Part]) {
        let wall = self.began.elapsed().as_secs_f64();
        let secs = |d: Duration| d.as_secs_f64();
        let share = |d: Duration| 100.0 * secs(d) / wall;
        let millions = self.ledgers as f64 / 1e6;

        println!();
        println!(
            "{} ledgers in {wall:.1}s = {:.1} ledgers/sec",
            self.ledgers,
            self.rate()
        );
        println!(
            "{} txs, {} ops, {} events",
            self.transactions, self.operations, self.events
        );
        println!();
        println!("main loop      time    share");
        for (name, d) in [
            ("wait", self.wait),
            ("extract", self.extract),
            ("insert", self.insert),
        ] {
            println!("{name:<10} {:>7.1}s  {:>5.1}%", secs(d), share(d));
        }
        println!();
        println!("in parallel    time   at once");
        for (name, d) in [
            ("download", self.fetched.download),
            ("decompress", self.fetched.decompress),
            ("decode", self.fetched.decode),
        ] {
            println!("{name:<10} {:>7.1}s  {:>6.1}", secs(d), secs(d) / wall);
        }
        println!();
        println!(
            "downloaded {:.1} MB = {:.1} MB/s, {retries} retries",
            bytes as f64 / 1e6,
            bytes as f64 / 1e6 / wall
        );
        println!();
        println!("table            rows    on disk  uncompressed  GB per 1M ledgers");
        for p in parts {
            println!(
                "{:<12} {:>8} {:>7.1} MB  {:>9.1} MB  {:>17.1}",
                p.table,
                p.rows,
                p.compressed as f64 / 1e6,
                p.uncompressed as f64 / 1e6,
                p.compressed as f64 / 1e9 / millions
            );
        }
        println!();
        println!(
            "1M ledgers at this rate: {:.1} hours",
            1e6 / self.rate() / 3600.0
        );
    }
}

async fn parts(client: &Client) -> Result<Vec<Part>> {
    Ok(client
        .query(
            "SELECT table, sum(rows) AS rows, sum(data_compressed_bytes) AS compressed,
                    sum(data_uncompressed_bytes) AS uncompressed
             FROM system.parts
             WHERE database = ? AND active AND table != 'checkpoint'
             GROUP BY table ORDER BY table",
        )
        .bind(DATABASE)
        .fetch_all()
        .await?)
}

#[tokio::main]
async fn main() -> Result<()> {
    let usage = "usage: bench <start> <end> [concurrency] [batch]";
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| -> Result<Option<u32>> {
        args.get(i).map(|a| a.parse().context(usage)).transpose()
    };
    let start = number(0)?.context(usage)?;
    let end = number(1)?.context(usage)?;
    let concurrency = number(2)?.unwrap_or(64) as usize;
    let batch = number(3)?.map_or(BATCH_LEDGERS, |b| b as usize);

    let url = std::env::var("CLICKHOUSE_URL").unwrap_or_else(|_| "http://localhost:8123".into());
    let client = Client::default().with_url(&url);
    client
        .query("DROP DATABASE IF EXISTS ?")
        .bind(Identifier(DATABASE))
        .execute()
        .await?;
    let mut plugin = ClickHousePlugin::connect(client, DATABASE).await?;
    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE).await?;
    println!(
        "{start}..={end} into {url}, database {DATABASE}, concurrency {concurrency}, batch {batch}"
    );

    let mut bench = Bench::new();
    let result = tokio::select! {
        result = bench.run(&lake, &mut plugin, start, end, concurrency, batch) => result,
        _ = tokio::signal::ctrl_c() => {
            println!("\nstopped, numbers cover what was stored so far");
            Ok(())
        }
    };
    result?;

    let stats = lake.stats();
    bench.report(stats.bytes, stats.retries, &parts(plugin.client()).await?);
    Ok(())
}
