# address_index_plugin.rs

A [plugin](plugin.md) that stores [`addresses()`](addresses.md) in the `address_activity` table: "what did this account or contract do?"

```rust
let mut index = AddressIndexPlugin::connect(client, "stellar", network_id(PUBNET_PASSPHRASE)).await?;
ingest_range(&lake, &mut [&mut tables, &mut index], start..=end, 64, BATCH_LEDGERS).await?;
```

`connect` runs the same `schema.sql` as the [ClickHouse plugin](clickhouse_plugin.md), so both can share one database.

## address_activity

| Column | Type |
|---|---|
| `address` | `String` |
| `ledger_sequence` | `UInt32` |
| `transaction_index` | `UInt32` |
| `operation_index` | `Nullable(UInt32)` |
| `role` | `LowCardinality(String)` |

Sorted by `(address, ledger_sequence, transaction_index)`, so one address's history is one contiguous read, oldest first.

## Checkpoint

Own row in `checkpoint`, named `address_index`. It can be ahead of or behind `clickhouse`; [ingest](ingest.md) feeds each plugin only the ledgers it is missing.

| Step | What |
|---|---|
| `start` | read checkpoint C, delete `address_activity` rows above C |
| `on_ledger` | `addresses()` → buffer |
| `commit` | one INSERT into `address_activity`, then the checkpoint row, **last** |

## Tests

In `tests/address_index_live.rs`, skipped by default (need ClickHouse):

```bash
cargo test --test address_index_live -- --ignored
```

| Test | Checks |
|---|---|
| `write_then_read_back` | stored rows = `addresses()` of the fixture |
| `start_deletes_rows_above_checkpoint` | rows past the checkpoint are removed on restart |
| `runs_next_to_clickhouse_plugin` | needs network too: 65473815–65473819 with both plugins → both checkpoints at 65473819, 5 ledgers indexed; rerun adds nothing |

Prev: [addresses.md](addresses.md) · Next: [ingest_example.md](ingest_example.md)
