# examples/protocols.rs

Finds the first ledger of each protocol version since Soroban launched. These are the eras to sample in Phase 3.

```bash
cargo run --release --example protocols -- <end> [start]
```

`start` defaults to 50457424, the first Soroban ledger.

## Pubnet, up to 65874000

| Protocol | First ledger | Date |
|---|---|---|
| 20 | 50457424 | 2024-02-20 |
| 21 | 52180958 | 2024-06-18 |
| 22 | 54700475 | 2024-12-05 |
| 23 | 58762517 | 2025-09-03 |
| 24 | 59501299 | 2025-10-22 |
| 25 | 60889907 | 2026-01-22 |
| 26 | 62447231 | 2026-05-06 |
| 27 | 63386819 | 2026-07-08 |
| 28 | 64458446 | 2026-09-16 |
| 29 | 64717645 | 2026-10-01 |
| 30 | 65633432 | 2026-11-23 |

238 fetches, about a minute.

## How

- The protocol version only goes up, so binary search finds where it changes.
- Search `first..=end` for the first ledger with a higher version than the current one. Repeat until reaching the version at `end`.
- Each search takes ~24 fetches.

Prev: [ingest_example.md](ingest_example.md) · Next: [bench_example.md](bench_example.md)
