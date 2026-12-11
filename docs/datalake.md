# datalake.rs

Downloads ledgers from the data lake over HTTPS.

```
DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE)   reads .config.json
  └── fetch_batch(65473815)
        ├── object_key               FC18F9FF--…/FC18F2E8--65473815.xdr.zst
        ├── fetch_compressed         GET → 77 KB
        ├── decode_batch             on a blocking thread
        └── check range              file holds 65473815..65473815?
```

`PUBNET_URL` is the public pubnet data lake on AWS:
`https://aws-public-blockchain.s3.us-east-2.amazonaws.com/v1.1/stellar/ledgers/pubnet`

`PUBNET_PASSPHRASE` is pubnet's network passphrase: `Public Global Stellar Network ; September 2015`

## Functions

**`connect(base_url, network_passphrase)`**: downloads and validates `.config.json`. Fails with `WrongNetwork` if the lake is for a different network. Every other call uses that config, so a `DataLake` always knows its layout.

**`config()`**: the parsed config.

**`stats()`**: counts since `connect`, as a `Stats`:

| Field | Counts |
|---|---|
| `fetches` | downloads asked for, including `.config.json` |
| `retries` | extra tries after a timeout, dropped connection or `5xx` |
| `not_found` | `404`s. At the tip, one every poll |
| `bytes` | compressed bytes downloaded |

The counters are atomics, so reading them while downloads run in parallel is fine.

**`object_key(ledger)`**: the file path for a ledger. See [layout.md](layout.md).

**`fetch_compressed(ledger)`**: downloads the raw `.xdr.zst` bytes.

**`fetch_batch(ledger)`**: download + decode + check.
- Decoding uses the CPU, so it runs in `spawn_blocking` to keep the async runtime free.
- The file must hold exactly the ledgers `batch_range` expects, or it returns `UnexpectedBatch`.

**`get`**: private. One HTTP GET, with retries. `connect` and both fetches use it.
- `404` → `NotFound`. Normal at the live edge: the ledger isn't uploaded yet.
- Any other error status → `Http`.

## Retries

Each request times out after 30 s. A temporary failure waits, then tries again:

| Failure | Retried? |
|---|---|
| Timeout (no answer in 30 s) | yes |
| Dropped or refused connection | yes |
| `5xx` (S3 overloaded) | yes |
| `404` → `NotFound` | no |
| Other `4xx` → `Http` | no |
| `Decompress`, `Xdr`, `UnexpectedBatch` | no |

| Try | Waits before it |
|---|---|
| 1 | — |
| 2 | 1 s |
| 3 | 2 s |
| 4 | 4 s |
| 5 | 8 s |
| 6 | 16 s |

After 6 tries (~31 s of waiting) it returns the last error.

Missing and broken files come back straight away: waiting won't fix them. Decoding happens in `fetch_batch` after `get` returns, so it is outside the retry loop.

## Tests

Retry tests are in `src/datalake.rs`. They use a tiny local HTTP server, so no network is needed:

```bash
cargo test --lib datalake
```

| Test | Checks |
|---|---|
| `which_errors_are_retried` | Timeout, dropped/refused connection, `500`/`502`/`503` → retried. `400`/`403`/`404`, decode and config errors → not |
| `backoff_doubles` | Waits are 1, 2, 4, 8, 16 s |
| `retries_after_timeout` | No answer in time, then `200` → succeeds |
| `retries_after_server_error` | `503` then `200` → succeeds after 2 requests |
| `retries_after_dropped_connection` | Closed socket then `200` → succeeds |
| `not_found_is_not_retried` | `404` → `NotFound` after 1 request |
| `client_error_is_not_retried` | `403` → `Http` after 1 request |
| `decode_error_is_not_retried` | Broken file → `Decompress`, no second download |
| `counts_fetches_retries_and_not_found` | Config, then `503` and `404` → 2 fetches, 1 retry, 1 not found |

Live tests are in `tests/datalake_live.rs`. They need the network, so they're skipped by default:

```bash
cargo test -- --ignored
```

| Test | Checks |
|---|---|
| `reads_pubnet_config` | Pubnet config: 1 ledger per file, 64,000 per folder |
| `downloads_fixture_bytes` | Downloaded bytes equal `fixtures/` exactly |
| `downloads_early_fixture_bytes` | Same for the early fixture, ledger 50800000 |
| `fetches_and_decodes_batch` | Ledger 65473815, 154 transactions |
| `missing_ledger_is_not_found` | Ledger 0 isn't in the lake → `NotFound` |

Prev: [extract.md](extract.md) · Next: [fetch_batch.md](fetch_batch.md)
