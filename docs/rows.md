# rows.rs

Turns ledgers into flat rows, one list per table, ready to insert.

```
LedgerCloseMeta  →  Rows { ledgers, transactions, operations, events }
```

```rust
let mut rows = Rows::default();
rows.add(&meta, network_id(PUBNET_PASSPHRASE))?;
rows.add(&next_meta, network_id(PUBNET_PASSPHRASE))?;
```

`add` appends, so one `Rows` holds a whole batch.

## Rows

Built from the structs in [extract.md](extract.md). Every row also gets the ledger's `ledger_sequence` and `close_time`, so each table can be filtered by ledger or time on its own.

| Row | One per | Key |
|---|---|---|
| `LedgerRow` | ledger | `ledger_sequence` |
| `TransactionRow` | transaction | `ledger_sequence`, `transaction_index` |
| `OperationRow` | operation | `ledger_sequence`, `transaction_index`, `operation_index` |
| `EventRow` | event | `ledger_sequence`, `transaction_index`, `event_index` |

Differences from the `extract` structs:

| Field | Why |
|---|---|
| `index` → `transaction_index` / `operation_index` / `event_index` | `index` is a keyword in ClickHouse |
| `close_time` is `u32` | ClickHouse `DateTime` is u32 seconds, fine until 2106 |
| `EventRow.contract_id` is `""` when there is none | It's in the events table's sort key, which can't be nullable |

`body`, `result` and `return_value` are typed JSON strings. Event `topics` and `data` are readable JSON ([scval.md](scval.md)), and `xdr` holds the raw event.

## Functions

| Function | What |
|---|---|
| `add(meta, network_id)` | extract one ledger and append its rows |
| `extend(&other)` | append another `Rows`, e.g. one ledger into a plugin's batch |
| `ledger_count()` | ledgers in this batch |
| `is_empty()` | no ledgers yet |

## Tests

| Test | Checks |
|---|---|
| `one_ledger_to_rows` | Fixture → 1 ledger, 154 txs, 417 operations, 310 events |
| `every_row_carries_its_ledger` | Every row has the ledger's sequence and close time |
| `keys_are_unique` | Both fixtures: no two rows share a key |
| `rows_append` | Two `add`s → 2 ledgers, 308 txs |
| `extend_appends_every_table` | Two fixtures joined → 2 ledgers, every table adds up |

Prev: [follow_example.md](follow_example.md) · Next: [plugin.md](plugin.md)
