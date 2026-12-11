# sink.rs

A sink is where rows are stored. The `Sink` trait is the promise every backend keeps:

```rust
pub trait Sink {
    async fn start(&mut self) -> Result<Option<u32>>;
    async fn write(&mut self, rows: &Rows, up_to: u32) -> Result<()>;
}
```

| Method | Must |
|---|---|
| `start` | remove anything above the checkpoint (a batch that crashed halfway), then return the checkpoint. `None` = empty |
| `write` | store the rows, then move the checkpoint to `up_to`. The checkpoint goes **last** |

## Why it's exactly once

The checkpoint lives in the same store as the data, and only the checkpoint says what's stored.

| Crash happens… | Store has | On restart, `start`… |
|---|---|---|
| before `write` | batches up to C | nothing to clean, resume at C + 1 |
| after the rows, before the checkpoint | batches up to C, plus part of the next | deletes rows above C, resume at C + 1 |
| after the checkpoint | batches up to the new C | nothing to clean |

No ledger is lost and none is stored twice. Ctrl+C is just another crash.

**One writer per store.** `start` deletes everything above the checkpoint, so two engines writing to the same store would delete each other's rows.

## Backends

| Sink | Where |
|---|---|
| `ClickHouseSink` | [clickhouse_sink.md](clickhouse_sink.md) |
| `MemorySink` | tests only, in `src/sink.rs`. Can be told to crash on the Nth write, after the rows and before the checkpoint |

Prev: [rows.md](rows.md) · Next: [ingest.md](ingest.md)
