# examples/fetch_batch.rs

Fetches ledgers from pubnet and times each stage.

```bash
cargo run --release --example fetch_batch -- <ledger> [count]
```

```
    ledger     txs     zst KB      fetch     unzstd      parse     events
  50457424     343      227.5      1.28s     1.75ms     6.57ms     3.23ms

5 ledgers, 1413 txs, 5550 events
fetch               2.84s       1.8 ledgers/sec
unzstd + parse    33.98ms     147.2 ledgers/sec
events            14.63ms     341.7 ledgers/sec
```

| Column | Means |
|---|---|
| `zst KB` | Compressed file size |
| `fetch` | Download time |
| `unzstd` | zstd decompress time |
| `parse` | XDR decode time |
| `events` | `extract_events` time (events → JSON) |

## What the numbers say

First run: 20 recent ledgers, one at a time, one CPU core, a laptop → S3 us-east-2.

| Stage | Per ledger | One at a time | Target (~380 ledgers/sec) |
|---|---|---|---|
| Fetch | ~1.1 s | ~1 ledger/sec | Download hundreds at once |
| Decompress + parse | ~11 ms | ~94 ledgers/sec | ~4+ cores |

- **Fetch is the bottleneck.** ~1 s for ~250 KB is likely the network to us-east-2, not the CPU. Not measured yet: whether many downloads at once, or a server near S3, closes the gap.
- **Parse is ~3× unzstd.** It's the real CPU cost, as expected.
- Recent ledgers are busy (~350 txs). Early Soroban ledgers (Feb 2024, 5 ledgers from 50457424) were just as busy: ~280 txs and ~1,100 events each.
- **Event extraction costs ~3 ms per ledger**, about half of parse. Most of it is turning XDR into JSON.

## Code

- Reads `<ledger>` and optional `[count]` from the command line. `count` must be at least 1.
- Connects to `PUBNET_URL` with `PUBNET_PASSPHRASE`.
- For each ledger: `fetch_compressed` → `decompress` → `decode_xdr` → `extract_events`, timing each with `Instant`.
- Prints one line per ledger, then totals and ledgers/sec per stage.

Prev: [datalake.md](datalake.md) · Next: [checkpoint.md](checkpoint.md)
