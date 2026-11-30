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

Every request times out after 30 s, so a stuck download fails instead of hanging forever.

**`config()`**: the parsed config.

**`object_key(ledger)`**: the file path for a ledger. See [layout.md](layout.md).

**`fetch_compressed(ledger)`**: downloads the raw `.xdr.zst` bytes.

**`fetch_batch(ledger)`**: download + decode + check.
- Decoding uses the CPU, so it runs in `spawn_blocking` to keep the async runtime free.
- The file must hold exactly the ledgers `batch_range` expects, or it returns `UnexpectedBatch`.

**`get`**: private. One HTTP GET.
- `404` → `NotFound`. Normal at the live edge: the ledger isn't uploaded yet.
- Any other error status → `Http`.

## Tests

In `tests/datalake_live.rs`. They need the network, so they're skipped by default:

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
