# error.rs

The engine downloads a file, decompresses it and decodes it. Each error is one way that can fail.

| Error | Means |
|---|---|
| `Http` | Download failed (network, or no answer in 30 s) |
| `NotFound { key }` | No file for that ledger. Usually it isn't uploaded yet, so wait and retry |
| `Decompress` | File isn't valid zstd (corrupt or cut short) |
| `Xdr` | Bytes don't match the schema. Usually a new Stellar protocol: upgrade `stellar-xdr` |
| `ConfigParse` | `.config.json` isn't valid JSON |
| `InvalidConfig` | `.config.json` has values we can't use |
| `WrongNetwork` | The data lake is for another network (e.g. testnet instead of pubnet) |
| `UnexpectedBatch` | Downloaded file holds different ledgers than asked for |
| `MissingEnvelope { ledger, hash }` | A result has no matching transaction. Usually the wrong network passphrase |
| `Serialize` | Couldn't turn an operation into JSON |
| `CheckpointRead` | Checkpoint file exists but can't be read |
| `CheckpointWrite` | Couldn't write or rename the checkpoint file |
| `InvalidCheckpoint` | Checkpoint file doesn't hold a ledger number |
| `Task` | The decode thread crashed |

Errors that wrap another error don't repeat it in their message. `anyhow` prints the cause on its own line.

`Result<T>` is short for `Result<T, Error>`.

Prev: [lib.md](lib.md) · Next: [config.md](config.md)
