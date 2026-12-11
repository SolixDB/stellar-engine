# layout.rs

Turns a ledger number into the path of its file in the data lake.

```
ledger 65473815  →  FC18F9FF--65472000-65535999/FC18F2E8--65473815.xdr.zst
                    └── folder: 64,000 ledgers ┘ └── file: 1 ledger ──┘
```

## How a path is built

1. **Folder:** round the ledger down to a multiple of 64,000.
   `65473815 → 65472000 to 65535999`
2. **File:** round down to a multiple of `ledgers_per_batch`. On pubnet that's 1, so the file is just the ledger.
   `65473815 → 65473815`
3. **Prefix:** `u32::MAX - start` in 8-digit hex. Names count down, so the newest files list first in S3.
   `4294967295 - 65473815 = FC18F2E8`

If a file holds more than one ledger, its end is added: `FFFFFFBF--64-127.xdr.zst`.
If there's one file per folder, there's no folder.

Same rules as Galexie's [`GetObjectKeyFromSequenceNumber`](https://github.com/stellar/go-stellar-sdk/blob/main/support/datastore/schema.go).

## Functions

**`object_key(config, ledger)`**: the full path.

**`batch_range(config, ledger)`**: first and last ledger in that file. `fetch_batch` uses it to check the decoded file is the right one.

**`range`**: rounds down to a multiple of `size`, returns `(start, end)`.

**`prefix`**: the 8-digit hex part.

## Tests

| Test | Ledger | Checks |
|---|---|---|
| `matches_fixture` | 65473815 | Same name as the real file in `fixtures/` |
| `first_ledger_of_partition` | 65472000 | First in folder |
| `last_ledger_of_partition` | 65535999 | Last in folder |
| `next_partition` | 65536000 | Moves to the next folder |
| `multi_ledger_batch` | 100 | 64 ledgers per file adds `-end` |
| `no_partition_dir` | 65473815 | 1 file per folder → no folder |
| `last_ledger_does_not_overflow` | `u32::MAX` | No crash at the top |

Prev: [config.md](config.md) · Next: [decode.md](decode.md)
