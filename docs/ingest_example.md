# examples/ingest.rs

Stores pubnet ledgers in ClickHouse, a range or following the tip. Prints one line per batch.

```bash
cargo run --release --example ingest -- range <start> <end> [concurrency] [batch]
cargo run --release --example ingest -- follow <start> [concurrency] [batch]
```

| Env | Default |
|---|---|
| `CLICKHOUSE_URL` | `http://localhost:8123` |
| `CLICKHOUSE_DATABASE` | `stellar` |

`concurrency` defaults to 64, `batch` to 100 ledgers.

```
writing to http://localhost:8123, database stellar
clickhouse is empty
...
  65474314   100 ledgers   25149 txs    83318 events     59.0 ledgers/sec   2330909s old  0 retries
  65474414   100 ledgers   23709 txs    86294 events     63.0 ledgers/sec   2330411s old  0 retries
^C
stopped, rerun to continue from the last stored ledger
```

```
writing to http://localhost:8123, database stellar
clickhouse holds up to 65474414
  65474514   100 ledgers   24591 txs    86576 events     32.2 ledgers/sec   2329916s old  0 retries
...
done
```

| Column | Means |
|---|---|
| 1 | Last ledger in the batch (the new checkpoint) |
| 2–4 | Ledgers, transactions, events in the batch |
| 5 | Ledgers per second since the run started |
| 6 | Seconds since the last ledger closed: how far behind the tip |
| 7 | Download retries so far |

## Stopping

Ctrl+C can land in the middle of a batch. That's fine: the next run's `start` deletes the half-written batch and resumes after the checkpoint.

Checked on 1,000 ledgers stopped halfway and resumed: 1,000 ledgers, 276,718 transactions, 871,776 events, all keys distinct.

To start over, drop the database: `DROP DATABASE stellar`.

## Code

- `Progress` is a plugin that wraps `ClickHousePlugin`: it counts rows in `on_ledger` and prints after each `commit`. The engine only sees a `Plugin`.
- `AddressIndexPlugin` runs next to it in the same database, with its own checkpoint.
- Calls `ingest_range` or `ingest_follow` with both plugins.
- Stops on Ctrl+C (`tokio::select!` with `ctrl_c`).

Prev: [address_index_plugin.md](address_index_plugin.md) · Next: [protocols_example.md](protocols_example.md)
