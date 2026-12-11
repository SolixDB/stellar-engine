# examples/replay.rs

Replays a range of pubnet ledgers, prints progress, and resumes after Ctrl+C.

```bash
cargo run --release --example replay -- <start> <end> [concurrency]
```

`concurrency` is how many downloads run at once (default 64).

```
replaying 65473815..=65474314, 500 ledgers, 32 downloads at once
  65473920      106/500       4.5 ledgers/sec    0 retries
  65473942      128/500       5.2 ledgers/sec    0 retries
^C
stopped, progress saved to replay.checkpoint
```

```
replay.checkpoint holds 65473951
replaying 65473952..=65474314, 363 ledgers, 32 downloads at once
  65473952        1/363       0.8 ledgers/sec    0 retries
...
363 ledgers, 86165 txs in 57.99s, 6.3 ledgers/sec, 0 retries
```

| Column | Means |
|---|---|
| 1 | Last ledger handled |
| 2 | Ledgers done / ledgers to do this run |
| 3 | Ledgers per second since this run started |
| 4 | Download retries so far (`lake.stats().retries`) |

## Checkpoint

Progress goes to `replay.checkpoint` in the current folder, saved at most once a second and when it stops.

| Situation | What happens |
|---|---|
| No `replay.checkpoint` | Starts at `<start>` |
| Holds `n` | Starts at `n + 1` |
| Holds `<end>` or later | Prints `nothing to do` |
| Ctrl+C | Saves the last ledger handled and exits; rerun to continue |

To start over, delete `replay.checkpoint`. The file doesn't remember which range it belongs to, so delete it before replaying a different range.

## Code

- Reads `<start>`, `<end>` and optional `[concurrency]` from the command line. `start` must be at most `end`.
- Loads `replay.checkpoint` to print where it resumes.
- Calls `replay` with a handler that counts ledgers and transactions, printing a progress line at most once a second and after the last ledger.
- Stops on Ctrl+C (`tokio::select!` with `ctrl_c`). Dropping the replay saves the checkpoint.
- Prints totals, ledgers/sec and retries at the end.

Prev: [replay.md](replay.md) · Next: [follow.md](follow.md)
