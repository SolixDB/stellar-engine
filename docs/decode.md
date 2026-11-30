# decode.rs

Turns a downloaded `.xdr.zst` file into Rust types.

```
.xdr.zst  →  zstd  →  XDR bytes  →  LedgerCloseMetaBatch
 77 KB              602 KB          1 ledger, 154 txs
```

## What's inside

```
LedgerCloseMetaBatch
├── start_sequence      65473815
├── end_sequence        65473815
└── ledger_close_metas  one per ledger
    └── LedgerCloseMeta (V0 | V1 | V2)
        ├── ledger_header   sequence, close time, protocol
        ├── tx_set          transactions sent in
        └── tx_processing   one result + changes per transaction
```

| Version | When |
|---|---|
| V0 | Before Soroban |
| V1 | Soroban (protocol 20). The early fixture is V1 |
| V2 | Now. The fixture is V2 (protocol 29) |

The versions hold the same fields we need, so the helpers just `match` on all three.

## Functions

**`decode_batch(compressed)`**: `decompress` then `decode_xdr`. No network, no async. Decoding is the slow part of replay, so it stays a plain function that can run on many threads later.

**`decompress(compressed)`**: zstd → XDR bytes. Bad zstd → `Error::Decompress`.

**`decode_xdr(xdr)`**: XDR bytes → `LedgerCloseMetaBatch`. Bad XDR → `Error::Xdr`. Nesting is capped at 500 levels, so a malicious file can't overflow the stack.

The two are separate so each can be timed (see [fetch_batch.md](fetch_batch.md)).

**`ledger_sequence(meta)`**: the ledger's number, from its header.

**`transaction_count(meta)`**: number of transactions in the ledger, failed ones included.

**`header`**: crate-only. Gets the header out of any version. Also used by [extract.rs](extract.md).

## Tests

In `tests/decode_fixture.rs`, using the real file in `fixtures/`.

| Test | Checks |
|---|---|
| `decodes_fixture` | Ledger 65473815, V2, 154 transactions (Horizon: 120 ok + 34 failed) |
| `rejects_corrupt_zstd` | Not zstd → `Decompress` |
| `rejects_bad_xdr` | Valid zstd, junk inside → `Xdr` |
| `rejects_truncated_file` | Half a file → error |

Prev: [layout.md](layout.md) · Next: [extract.md](extract.md)
