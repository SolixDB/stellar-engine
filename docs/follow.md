# follow.rs

Follows the tip of the data lake: hands each new ledger to your handler, in order, and saves a checkpoint as it goes. When it starts far behind, it catches up by downloading in parallel first. It never stops by itself.

```rust
follow(&lake, 61000000, 64, Path::new("checkpoint"), async |meta| {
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
| `start` | first ledger, used only when there is no checkpoint |
| `concurrency` | downloads in flight while catching up (`0` is treated as `1`) |
| `checkpoint` | path of the checkpoint file |
| `handler` | `async` closure called once per ledger with its `LedgerCloseMeta` |

## Catch up, then follow

| Phase | What |
|---|---|
| start | `checkpoint::load`: if it holds `n`, start at `n + 1`. Otherwise at `start` |
| catch up | download the next `concurrency` ledgers at once. Results come back in order, so the handler still sees one ledger after another |
| switch | first `NotFound` → reached the tip. Downloads still running are cancelled |
| follow | download one ledger. `NotFound` → not uploaded yet: wait 5 s and try again |

Each ledger goes to `handler`, then the `Saver`, in both phases. It saves at most once a second, and once more when `follow` returns (see [checkpoint.md](checkpoint.md#functions)).

A new ledger closes about every 5 s, so at the tip it downloads one at a time. Once following, it stays there: if the handler falls behind, it catches up one ledger at a time. A restart catches up in parallel again.

The checkpoint wins over `start`. `replay` is different: it starts at whichever is later.

## Errors

| Error | What happens |
|---|---|
| `NotFound` | catching up: switch to following. Following: wait 5 s and try again, forever |
| timeout, dropped connection, `5xx` | retried inside `fetch_batch` (see [datalake.md](datalake.md#retries)) |
| anything else, or `handler` fails | returned. The checkpoint holds the last ledger whose handler returned `Ok` |

## Tests

Offline, in `src/follow.rs`. It waits a real 5 s:

| Test | Checks |
|---|---|
| `switches_to_tip_on_not_found_then_waits` | Checkpoint at 65473814, `concurrency` 1 → catching up gets `404` and switches; following gets `404`, waits 5 s, asks again, handles 65473815 |

Live, in `tests/follow_live.rs`. They need the network, so they're skipped by default:

```bash
cargo test --test follow_live -- --ignored
```

| Test | Checks |
|---|---|
| `follows_in_order_and_saves_checkpoint` | `concurrency` 4, so all of it is catching up: 65473815–65473818 arrive in order; handler stops at 65473818 → checkpoint 65473817 |
| `resumes_after_checkpoint` | Checkpoint at 65473816, `start` 1 → starts at 65473817 |
| `catches_up_to_tip_and_handles_a_new_ledger` | Starts at `tip - 10`, catches up, handles `tip + 1` (not uploaded when the test started) → checkpoint `tip` |
| `rerun_continues_without_gap_or_repeat` | First run stops at `tip - 5` → checkpoint `tip - 6`. Rerun gets `tip - 5`…`tip + 1`: no gap, nothing from the first run again |

The last two find `tip` by probing the lake: double the step until `NotFound`, then binary search. They wait for real new ledgers, about 5–15 s. Each run gives up after 120 s, so a stalled lake fails the test instead of hanging it.

Prev: [replay_example.md](replay_example.md) · Next: [follow_example.md](follow_example.md)
