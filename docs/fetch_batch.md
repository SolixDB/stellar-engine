# examples/fetch_batch.rs

Fetches ledgers from pubnet and times each stage.

```bash
cargo run --release --example fetch_batch -- <ledger> [count]
```

```
    ledger     txs     zst KB      fetch     unzstd      parse
  65474600     564      260.5      1.09s     3.04ms     7.92ms

20 ledgers, 6959 txs
fetch              26.12s       0.8 ledgers/sec
unzstd + parse   213.33ms      93.8 ledgers/sec
```

| Column | Means |
|---|---|
| `zst KB` | Compressed file size |
| `fetch` | Download time |
| `unzstd` | zstd decompress time |
| `parse` | XDR decode time |

## What the numbers say

First run: 20 recent ledgers, one at a time, one CPU core, a laptop → S3 us-east-2.

| Stage | Per ledger | One at a time | Target (~380 ledgers/sec) |
|---|---|---|---|
| Fetch | ~1.1 s | ~1 ledger/sec | Download hundreds at once |
| Decompress + parse | ~11 ms | ~94 ledgers/sec | ~4+ cores |

- **Fetch is the bottleneck.** ~1 s for ~250 KB is likely the network to us-east-2, not the CPU. Not measured yet: whether many downloads at once, or a server near S3, closes the gap.
- **Parse is ~3× unzstd.** It's the real CPU cost, as expected.
- Recent ledgers are busy (~350 txs). Older Soroban-era ledgers are probably smaller and faster to decode. Not measured yet.

## Code

- Reads `<ledger>` and optional `[count]` from the command line. `count` must be at least 1.
- Connects to `PUBNET_URL` with `PUBNET_PASSPHRASE`.
- For each ledger: `fetch_compressed` → `decompress` → `decode_xdr`, timing each with `Instant`.
- Prints one line per ledger, then totals and ledgers/sec per stage.

Prev: [datalake.md](datalake.md)
