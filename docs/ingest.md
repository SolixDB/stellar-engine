# ingest.rs

Downloads ledgers, turns them into rows, and hands them to one or more [plugins](plugin.md), committing in batches. Like `replay` and `follow`, but the checkpoint lives in the plugin's store, not a file.

```rust
let mut plugin = ClickHousePlugin::connect(Client::default().with_url(url), "stellar").await?;
ingest_range(&lake, &mut [&mut plugin], 50457424..=65000000, 64, BATCH_LEDGERS).await?;
ingest_follow(&lake, &mut [&mut plugin, &mut other], 50457424, 64, BATCH_LEDGERS).await?;
```

## Functions

| Function | Like | Ends |
|---|---|---|
| `ingest_range(lake, plugins, start..=end, concurrency, batch_ledgers)` | `replay` | after `end` |
| `ingest_follow(lake, plugins, start, concurrency, batch_ledgers)` | `follow` | never |

## Steps

| Step | What |
|---|---|
| 1 | `start()` on each plugin: clean up a crashed batch, get its checkpoint C |
| 2 | each plugin needs C + 1 onward. No checkpoint → `start`. The checkpoint wins, so a store never has a gap |
| 3 | download from the lowest of those, in order, like `replay` / `follow`. All plugins done → nothing to download |
| 4 | `Rows::add` each ledger once, then `on_ledger(meta, rows)` on every plugin that needs it |
| 5 | when the batch is full, at the tip, or at the end of the range: `commit(last)` on every plugin that got ledgers, in list order |

## Several plugins

Each plugin has its own checkpoint, so they don't have to be in step.

| Case | What happens |
|---|---|
| a plugin is added later | it starts from `start`; the others skip ledgers they already have until it catches up |
| one plugin's `commit` fails after another's worked | ingest stops. Next run: the one that worked is ahead, the failed one rolls back and redoes its batch. Neither stores a ledger twice |
| no plugins | returns right away |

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
| `plugin_ahead_skips_what_it_has` | one at 100, one new → the first gets 101–250, the second 1–250 |
| `one_plugin_crashing_keeps_the_other_committed` | 2nd commit fails for one → the other is at 200, it's at 100; rerun → both 1–250, each once |
| `range_runs_only_the_plugin_behind` | one plugin done, one empty → only the empty one gets the ledger, one file downloaded |
| `no_plugins_does_nothing` | empty list → range and follow return without downloading |

Prev: [plugin.md](plugin.md) · Next: [clickhouse_plugin.md](clickhouse_plugin.md)
