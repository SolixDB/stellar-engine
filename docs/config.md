# config.rs

Every data lake has a `.config.json` that says how its files are laid out.

```json
{
  "networkPassphrase": "Public Global Stellar Network ; September 2015",
  "version": "1.0",
  "compression": "zstd",
  "ledgersPerBatch": 1,
  "batchesPerPartition": 64000
}
```

| Field | Means |
|---|---|
| `network_passphrase` | Which network (pubnet, testnet). Needed later to compute transaction hashes |
| `version` | Layout version |
| `compression` | Always `zstd` |
| `ledgers_per_batch` | Ledgers per file (1 on pubnet) |
| `batches_per_partition` | Files per folder (64,000) |

## Functions

**`from_json`**: parse + validate. The only way to make a config.

**`ledgers_per_partition`**: ledgers per folder = 1 × 64,000. Used to find a ledger's folder:

```
65473815 / 64000 = 1023  →  folder 65472000-65535999
```

**`validate`**: rejects configs that would break later:
- compression isn't `zstd`
- a size is `0` (we divide by it)
- folder size overflows `u32`

Prev: [error.md](error.md) · Next: [layout.md](layout.md)
