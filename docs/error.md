# error.rs

The engine downloads a file, decompresses it and decodes it. Each error is one way that can fail.

| Error | Means |
|---|---|
| `Http` | Download failed (network, timeout) |
| `NotFound { key }` | No file for that ledger. Usually it isn't uploaded yet, so wait and retry |
| `Decompress` | File isn't valid zstd (corrupt or cut short) |
| `Xdr` | Bytes don't match the schema. Usually a new Stellar protocol: upgrade `stellar-xdr` |
| `ConfigParse` | `.config.json` isn't valid JSON |
| `InvalidConfig` | `.config.json` has values we can't use |
| `UnexpectedBatch` | Downloaded file holds different ledgers than asked for |
| `Task` | The decode thread crashed |

`Result<T>` is short for `Result<T, Error>`.

Prev: [lib.md](lib.md) · Next: [config.md](config.md)
