# replay.rs

Downloads a range of ledgers in parallel, hands them to your handler in order, and saves a checkpoint as it goes.

```rust
replay(&lake, 50457424..=50457500, 64, Path::new("checkpoint"), async |meta| {
    let events = extract_events(&meta)?;
    // store them
    Ok::<_, Error>(())
})
.await?;
```

## Arguments

| Arg | What |
|---|---|
| `lake` | a connected `DataLake` |
| `start..=end` | ledgers to replay, both ends included |
| `concurrency` | downloads in flight at once (0 counts as 1) |
| `checkpoint` | path of the checkpoint file |
| `handler` | `async` closure called once per ledger with its `LedgerCloseMeta` |

## Steps

| Step | What |
|---|---|
| 1 | `checkpoint::load`: if it holds `n`, start at `n + 1` |
| 2 | checkpoint already at or past `end` → return, nothing to do |
| 3 | download up to `concurrency` batches at once |
| 4 | call `handler` for each ledger, in ledger order, one at a time |
| 5 | after each ledger, tell the `Saver` (saves at most once a second, see [checkpoint.md](checkpoint.md#functions)) |
| 6 | on return, `Ok` or error, save the last ledger handled |

Downloads run in parallel, but the handler never does: ledger `n + 1` is only handled after ledger `n` returns `Ok`.

## Errors

Downloads retry by themselves (see [datalake.md](datalake.md)): a timeout, dropped connection or `5xx` waits 1 s, 2 s, 4 s… and tries again, up to 5 times. Only that one download waits. The others keep going, and the handler picks up where it was once the ledger arrives. A short network blip during a long backfill doesn't stop the replay.

The first error that is left after retrying stops the replay. The checkpoint still holds the last ledger whose handler returned `Ok`, so running again resumes right after it.

| Error from | Returned as |
|---|---|
| download, decode, checkpoint | `Error`, converted into your `E` |
| `handler` | your `E` as-is |

The handler picks the error type `E`; it only needs `From<stellar_engine::Error>`. `anyhow::Error` works.

## Tests

In `tests/replay_live.rs`. They need the network, so they're skipped by default:

```bash
cargo test -- --ignored
```

| Test | Checks |
|---|---|
| `replays_in_order_and_saves_checkpoint` | 65473815–65473819 arrive in order; checkpoint ends at 65473819 |
| `resumes_after_checkpoint` | Checkpoint at 65473816 → only 65473817 and 65473818 are handled |
| `done_range_does_nothing` | Checkpoint at the end → handler never called |
| `rerun_after_crash_resumes_at_crashed_ledger` | Handler fails at 65473817 → checkpoint stays at 65473816; rerun handles 65473817–65473819 |

Prev: [checkpoint.md](checkpoint.md) · Next: [replay_example.md](replay_example.md)
