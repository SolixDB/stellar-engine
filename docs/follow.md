# follow.rs

Follows the tip of the data lake: hands each new ledger to your handler, in order, and saves a checkpoint after each one. It never stops by itself.

```rust
follow(&lake, 61000000, Path::new("checkpoint"), async |meta| {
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
| `checkpoint` | path of the checkpoint file |
| `handler` | `async` closure called once per ledger with its `LedgerCloseMeta` |

## Steps

| Step | What |
|---|---|
| 1 | `checkpoint::load`: if it holds `n`, start at `n + 1`. Otherwise at `start` |
| 2 | `fetch_batch` the next ledger |
| 3 | `NotFound` → not uploaded yet: wait 5 s, go to 2 |
| 4 | call `handler`, then `checkpoint::save` |
| 5 | move to the next ledger, go to 2 |

A new ledger closes about every 5 s, so it downloads one at a time.

The checkpoint wins over `start`. `replay` is different: it starts at whichever is later.

## Catching up

Downloading one ledger at a time is slow when you start far behind the tip. Catch up with `replay` first, then `follow` with the same checkpoint file:

```rust
replay(&lake, start..=near_tip, 64, path, &mut handle).await?;
follow(&lake, start, path, &mut handle).await?;
```

## Errors

| Error | What happens |
|---|---|
| `NotFound` | wait 5 s and try again, forever |
| timeout, dropped connection, `5xx` | retried inside `fetch_batch` (see [datalake.md](datalake.md#retries)) |
| anything else, or `handler` fails | returned. The checkpoint holds the last ledger whose handler returned `Ok` |

## Tests

Offline, in `src/follow.rs`. It waits a real 5 s:

| Test | Checks |
|---|---|
| `waits_on_not_found_then_handles_ledger` | Checkpoint at 65473814 → asks for 65473815, gets `404`, waits 5 s, asks again, handles it |

Live, in `tests/follow_live.rs`. They need the network, so they're skipped by default:

```bash
cargo test -- --ignored
```

| Test | Checks |
|---|---|
| `follows_in_order_and_saves_checkpoint` | 65473815–65473818 arrive in order; handler stops at 65473818 → checkpoint 65473817 |
| `resumes_after_checkpoint` | Checkpoint at 65473816, `start` 1 → starts at 65473817 |

Prev: [replay_example.md](replay_example.md)
