# error.rs

The engine downloads a file, decompresses it and decodes it. Each error is one way that can fail.

| Error | Means | Retried? |
|---|---|---|
| `Http` | Download failed: timeout (30 s), dropped connection, or an error status | timeout, connection, `5xx`: yes. `4xx`: no |
| `NotFound { key }` | No file for that ledger. Usually it isn't uploaded yet, so try again later. `follow` does this itself | no |
| `Decompress` | File isn't valid zstd (corrupt or cut short) | no |
| `Xdr` | Bytes don't match the schema. Usually a new Stellar protocol: upgrade `stellar-xdr` | no |
| `ConfigParse` | `.config.json` isn't valid JSON | no |
| `InvalidConfig` | `.config.json` has values we can't use | no |
| `WrongNetwork` | The data lake is for another network (e.g. testnet instead of pubnet) | no |
| `UnexpectedBatch` | Downloaded file holds different ledgers than asked for | no |
| `MissingEnvelope { ledger, hash }` | A result has no matching transaction. Usually the wrong network passphrase | no |
| `Serialize` | Couldn't turn an operation into JSON | no |
| `CheckpointRead` | Checkpoint file exists but can't be read | no |
| `CheckpointWrite` | Couldn't write or rename the checkpoint file | no |
| `InvalidCheckpoint` | Checkpoint file doesn't hold a ledger number | no |
| `Task` | The decode thread crashed | no |

Retried errors wait 1 s, 2 s, 4 s, 8 s, 16 s between tries. An `Http` error you get back has already been retried if it could be. See [datalake.md](datalake.md#retries).

Errors that wrap another error don't repeat it in their message. `anyhow` prints the cause on its own line.

`Result<T>` is short for `Result<T, Error>`.

Prev: [lib.md](lib.md) · Next: [config.md](config.md)
