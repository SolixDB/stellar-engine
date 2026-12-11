# examples/follow.rs

Follows pubnet from a ledger to the tip and keeps going, printing one line per ledger. Resumes after Ctrl+C.

```bash
cargo run --release --example follow -- <start> [concurrency]
```

`concurrency` is how many downloads run at once while catching up (default 64). At the tip it downloads one at a time.

```
following from 65822100, 64 downloads while catching up
  65822100    352 txs     316s old
  65822101    356 txs     312s old
...
  65822174    352 txs       4s old
  65822175    369 txs       5s old
  65822176    394 txs       6s old
^C
stopped, progress saved to follow.checkpoint
```

Every 5 s it also prints a status line:

```
    status  62.2 ledgers/sec  0 retries
```

```
follow.checkpoint holds 65822176
following from 65822177, 64 downloads while catching up
...
```

| Column | Means |
|---|---|
| 1 | Ledger |
| 2 | Transactions in it |
| 3 | Seconds since it closed: how far behind the tip it is |

While catching up, the age is large and drops fast. At the tip, a line appears about every 5 s and the age stays around 5–15 s.

## Checkpoint

Progress goes to `follow.checkpoint` in the current folder, saved at most once a second and when it stops.

| Situation | What happens |
|---|---|
| No `follow.checkpoint` | Starts at `<start>` |
| Holds `n` | Starts at `n + 1`, `<start>` is ignored |
| Ctrl+C | Saves the last ledger handled and exits; rerun to continue |

To start somewhere else, delete `follow.checkpoint`.

## Code

- Reads `<start>` and optional `[concurrency]` from the command line.
- Loads `follow.checkpoint` to print where it resumes.
- Calls `follow` with a handler that prints the ledger, its transaction count, and `now - close_time` from `extract_ledger`.
- Every 5 s, prints ledgers/sec over those 5 s and `lake.stats().retries`.
- Never ends by itself. Stops on Ctrl+C, which drops `follow` and saves the checkpoint.

Prev: [follow.md](follow.md) · Next: [rows.md](rows.md)
