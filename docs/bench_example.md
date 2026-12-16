# examples/bench.rs

Stores a range of pubnet ledgers in ClickHouse and shows where the time goes.

```bash
cargo run --release --example bench -- <start> <end> [concurrency] [batch]
```

| Env | Default |
|---|---|
| `CLICKHOUSE_URL` | `http://localhost:8123` |

`concurrency` defaults to 64, `batch` to 100 ledgers. Every run drops and recreates the `stellar_bench` database, so each run starts empty and real data in `stellar` is never touched.

```
65473815..=65474814 into http://localhost:8123, database stellar_bench, concurrency 64, batch 100
  65474014       200 ledgers    36.8 ledgers/sec
...

1000 ledgers in 28.9s = 34.6 ledgers/sec
276718 txs, 569345 ops, 871776 events

main loop      time    share
wait          23.2s   80.1%
extract        3.4s   11.9%
insert         1.7s    6.0%

in parallel    time   at once
download     787.2s    27.2
decompress     0.8s     0.0
decode         3.9s     0.1

downloaded 158.1 MB = 5.5 MB/s, 0 retries

table            rows    on disk  uncompressed  GB per 1M ledgers
events         871776    32.3 MB      403.2 MB               32.3
ledgers          1000     0.1 MB        0.1 MB                0.1
operations     569345    84.1 MB      548.8 MB               84.1
transactions   276718    38.0 MB       62.3 MB               38.0

1M ledgers at this rate: 8.0 hours
```

## Stages

| Stage | Where | Means |
|---|---|---|
| wait | main loop | Waiting for the next file to finish downloading and decoding |
| extract | main loop | `Rows::add` + `on_ledger`: ledger → table rows → buffer |
| insert | main loop | `ClickHousePlugin::commit`: rows → ClickHouse |
| download | up to `concurrency` at once | HTTP GET of one `.xdr.zst`, retries included |
| decompress | blocking threads | zstd → XDR bytes |
| decode | blocking threads | XDR bytes → `LedgerCloseMetaBatch` |

- The main loop runs one thing at a time, so its three shares add up to about 100% of the run.
- Parallel stages overlap, so their time is the total across all tasks. **At once** = that total ÷ run time: how many were running on average.
- A large **wait** share means the engine is waiting on the data lake, not on the CPU or ClickHouse.

## Code

- Same pipeline as `ingest_range`: `buffered(concurrency)` downloads in file order, decoding runs on `spawn_blocking`, and rows go to `ClickHousePlugin`, which commits every `batch` ledgers.
- The pipeline is copied in here instead of calling `ingest_range`, so each stage can be timed.
- Sizes come from `system.parts` (active parts, checkpoint table left out).
- Ctrl+C stops the run and still prints the numbers for what was stored.

Prev: [protocols_example.md](protocols_example.md) · Next: [measure_example.md](measure_example.md)
