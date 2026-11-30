# extract.rs

Turns a decoded `LedgerCloseMeta` into plain structs the rest of the engine can store.

```
LedgerCloseMeta (V0 | V1 | V2)  →  Ledger
```

## Ledger

| Field | From | Fixture |
|---|---|---|
| `sequence` | `header.ledger_seq` | 65473815 |
| `hash` | `LedgerHeaderHistoryEntry.hash`, as hex | `eee3c847…252db6b6` |
| `close_time` | `header.scp_value.close_time`, Unix seconds | 1794655117 |
| `protocol_version` | `header.ledger_version` | 29 |

Hashes are hex strings so they go straight into JSON and ClickHouse.

## Functions

**`extract_ledger(meta)`**: reads the header fields above. Works on every `LedgerCloseMeta` version, using `header` from [decode.rs](decode.md).

## Tests

In `tests/extract_fixture.rs`, using the real file in `fixtures/`.

| Test | Checks |
|---|---|
| `extracts_ledger_header` | Sequence, hash, close time and protocol of ledger 65473815 |

Prev: [decode.md](decode.md) · Next: [datalake.md](datalake.md)
