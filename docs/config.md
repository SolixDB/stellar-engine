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
| `network_passphrase` | Which network (pubnet, testnet). Must match the one you asked for. Needed later to compute transaction hashes |
| `version` | Layout version |
| `compression` | Must be `zstd` |
| `ledgers_per_batch` | Ledgers per file (1 on pubnet) |
| `batches_per_partition` | Files per folder (64,000) |

## Functions

**`from_json(bytes, network_passphrase)`**: parse + validate. The only way to make a config.

**`ledgers_per_partition`**: ledgers per folder = 1 × 64,000. Used to find a ledger's folder:

```
65473815 / 64000 = 1023  →  folder 65472000-65535999
```

**`validate`**: rejects configs that would break later:
- passphrase isn't the expected network → `WrongNetwork`
- compression isn't `zstd`
- a size is `0` (we divide by it)
- folder size overflows `u32`

## Tests

| Test | Checks |
|---|---|
| `parses_pubnet_config` | pubnet config → 1 ledger per file, 64,000 per folder |
| `rejects_zero_batch_size` | `ledgersPerBatch: 0` → error |
| `rejects_unknown_compression` | `gzip` → error |
| `rejects_wrong_network` | pubnet config, testnet passphrase → `WrongNetwork` |

Prev: [error.md](error.md) · Next: [layout.md](layout.md)
