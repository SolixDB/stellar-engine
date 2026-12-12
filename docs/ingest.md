# ingest.rs

Downloads ledgers, turns them into rows, and hands them to a [plugin](plugin.md), committing in batches. Like `replay` and `follow`, but the checkpoint lives in the plugin's store, not a file.

```rust
let mut plugin = ClickHousePlugin::connect(Client::default().with_url(url), "stellar").await?;
ingest_range(&lake, &mut plugin, 50457424..=65000000, 64, BATCH_LEDGERS).await?;
ingest_follow(&lake, &mut plugin, 50457424, 64, BATCH_LEDGERS).await?;
```

## Functions

| Function | Like | Ends |
|---|---|---|
| `ingest_range(lake, plugin, start..=end, concurrency, batch_ledgers)` | `replay` | after `end` |
| `ingest_follow(lake, plugin, start, concurrency, batch_ledgers)` | `follow` | never |

## Steps

| Step | What |
|---|---|
| 1 | `plugin.start()`: clean up a crashed batch, get the checkpoint C |
| 2 | start at C + 1. No checkpoint → `start`. The checkpoint wins, so the store never has a gap |
| 3 | download in order, like `replay` / `follow` |
| 4 | `Rows::add` each ledger once, then `plugin.on_ledger(meta, rows)` |
| 5 | `plugin.commit(last)` when the batch is full, at the tip, or at the end of the range |

## When a batch is committed

| Mode | Committed when | Why |
|---|---|---|
| catching up | `batch_ledgers` ledgers buffered (`BATCH_LEDGERS` = 100) | ~25k txs, ~90k events per insert: big enough to be fast, small enough to stay one block |
| at the tip | every ledger | one ledger every ~5 s already fits ClickHouse's "≤ 1 insert/sec"; data is never late |
| end of range | whatever is left | |

Measured on 1,000 pubnet ledgers, 64 downloads at once:

| `batch_ledgers` | ledgers/sec |
|---|---|
| 50 | 43 |
| 100 | 72 |
| 500 | 66 |

Downloads set the pace, so bigger batches don't help.

## Errors

Any error stops ingest without committing the partial batch. The next run resumes after the checkpoint and redoes it.

## Tests

In `src/ingest.rs`, with `MemoryPlugin`, offline:

| Test | Checks |
|---|---|
| `writes_full_batches_then_the_rest` | 250 ledgers → commits of 100, 100, 50 |
| `writes_every_ledger_at_the_tip` | at the tip, one commit per ledger |
| `crash_before_checkpoint_is_rolled_back_on_start` | crash on the 2nd commit → `start` keeps 1–100; resuming gives 1–250, each once |
| `crash_on_first_write_leaves_nothing` | crash before any checkpoint → store is empty again |
| `range_resumes_after_checkpoint_and_cleans_up` | leftover rows above the checkpoint are removed, then the ledger is written once |
| `range_already_done_does_nothing` | checkpoint at the end → no commits |

Prev: [plugin.md](plugin.md) · Next: [clickhouse_plugin.md](clickhouse_plugin.md)
