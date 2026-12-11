# ingest.rs

Downloads ledgers, turns them into rows, and writes them to a sink in batches. Like `replay` and `follow`, but the checkpoint lives in the sink, not a file.

```rust
let mut sink = ClickHouseSink::connect(Client::default().with_url(url), "stellar").await?;
ingest_range(&lake, &mut sink, 50457424..=65000000, 64, BATCH_LEDGERS).await?;
ingest_follow(&lake, &mut sink, 50457424, 64, BATCH_LEDGERS).await?;
```

## Functions

| Function | Like | Ends |
|---|---|---|
| `ingest_range(lake, sink, start..=end, concurrency, batch_ledgers)` | `replay` | after `end` |
| `ingest_follow(lake, sink, start, concurrency, batch_ledgers)` | `follow` | never |

## Steps

| Step | What |
|---|---|
| 1 | `sink.start()`: clean up a crashed batch, get the checkpoint C |
| 2 | start at C + 1. No checkpoint → `start`. The checkpoint wins, so the store never has a gap |
| 3 | download in order, like `replay` / `follow` |
| 4 | `Rows::add` each ledger to the batch |
| 5 | write the batch when it's full, at the tip, or at the end of the range |

## When a batch is written

| Mode | Written when | Why |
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

Any error stops ingest without writing the partial batch. The next run resumes after the checkpoint and redoes it.

## Tests

In `src/ingest.rs`, with `MemorySink`, offline:

| Test | Checks |
|---|---|
| `writes_full_batches_then_the_rest` | 250 ledgers → writes of 100, 100, 50 |
| `writes_every_ledger_at_the_tip` | at the tip, one write per ledger |
| `crash_before_checkpoint_is_rolled_back_on_start` | crash on the 2nd write → `start` keeps 1–100; resuming gives 1–250, each once |
| `crash_on_first_write_leaves_nothing` | crash before any checkpoint → store is empty again |
| `range_resumes_after_checkpoint_and_cleans_up` | leftover rows above the checkpoint are removed, then the ledger is written once |
| `range_already_done_does_nothing` | checkpoint at the end → no writes |

Prev: [sink.md](sink.md) · Next: [clickhouse_sink.md](clickhouse_sink.md)
