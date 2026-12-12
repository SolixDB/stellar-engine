# clickhouse_plugin.rs

The ClickHouse [plugin](plugin.md): stores every ledger, transaction, operation and event.

```rust
let client = Client::default().with_url("http://localhost:8123");
let mut plugin = ClickHousePlugin::connect(client, "stellar").await?;
```

`connect` creates the database and tables if they don't exist (`src/schema.sql`), so running it twice is fine. The `clickhouse` crate is re-exported as `stellar_engine::clickhouse`. Set the user and password on the `Client`.

## Tables

All `MergeTree`, split by month (`toYYYYMM(close_time)`).

| Table | Sorted by | Fast for |
|---|---|---|
| `ledgers` | `ledger_sequence` | ledger and time ranges |
| `transactions` | `ledger_sequence, transaction_index` + bloom filter on `hash` | ranges, one tx by hash |
| `operations` | `ledger_sequence, transaction_index, operation_index` | everything in a tx or range |
| `events` | `contract_id, ledger_sequence, transaction_index, event_index` | everything one contract emitted |
| `checkpoint` | `plugin` | last ledger each plugin fully stored (`maxOrNull(ledger_sequence) WHERE plugin = name`) |

Every table has `fsync_after_insert = 1` and `fsync_part_directory = 1`. ClickHouse doesn't fsync by default, so a power cut could lose an insert it already confirmed.

## Checkpoint per plugin

The `checkpoint` table has one row per plugin, keyed by `name()`. Other plugins that store in the same database (an address index, say) keep their own checkpoint there without touching this one.

A database made before the `plugin` column existed fails on `start` with an `UNKNOWN_IDENTIFIER` error for `plugin`. Drop it and start again.

## on_ledger

Appends the ledger's rows to a buffer. Nothing is sent to ClickHouse yet.

## commit

| Step | What |
|---|---|
| 1 | one INSERT each into `ledgers`, `transactions`, `operations`, `events` |
| 2 | one INSERT into `checkpoint` with (`"clickhouse"`, `up_to`), **last** |

ClickHouse has no transactions across tables. Writing the checkpoint last plus `start`'s cleanup gives the same result.

## start

| Step | What |
|---|---|
| 1 | drop the buffer, read this plugin's checkpoint C (none → 0) |
| 2 | for each data table: any rows with `ledger_sequence > C`? |
| 3 | if so, `DELETE FROM table WHERE ledger_sequence > C`. It waits until the delete is done |

Step 3 only happens after a crash, and only touches one unfinished batch.

## Running ClickHouse locally

```bash
brew install --cask clickhouse
mkdir -p .clickhouse && cd .clickhouse && clickhouse server
```

Data goes in `.clickhouse/` (gitignored). The HTTP port is 8123.

## Tests

In `tests/clickhouse_live.rs`. They need a running ClickHouse (`CLICKHOUSE_URL`, default `http://localhost:8123`), so they're skipped by default. Each test uses its own database and drops it at the end.

```bash
cargo test --test clickhouse_live -- --ignored
```

| Test | Checks |
|---|---|
| `empty_database_has_no_checkpoint` | new database → `None`, all tables empty |
| `schema_can_be_created_twice` | `connect` again on the same database works |
| `checkpoint_is_per_plugin` | another plugin's checkpoint row is ignored and left alone |
| `write_then_read_back` | fixture → 1 / 154 / 417 / 310 rows; transactions and events read back equal |
| `start_deletes_rows_above_checkpoint` | rows for C + 1 without a checkpoint → `start` deletes them, C stays |
| `ingest_matches_the_data_lake` | needs network too: 65473815–65473819, batch 2 → txs per ledger match `transaction_count`; running again adds nothing |

Prev: [ingest.md](ingest.md) · Next: [ingest_example.md](ingest_example.md)
