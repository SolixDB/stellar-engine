# plugin.rs

A plugin is anything that does something with each ledger: stores rows, builds an index, sends alerts. The `Plugin` trait is the promise every plugin keeps:

```rust
#[async_trait]
pub trait Plugin: Send {
    fn name(&self) -> &str;
    async fn start(&mut self) -> Result<Option<u32>>;
    fn on_ledger(&mut self, meta: &LedgerCloseMeta, rows: &Rows) -> Result<()>;
    async fn commit(&mut self, up_to: u32) -> Result<()>;
}
```

| Method | Must |
|---|---|
| `name` | return a short, fixed name (`"clickhouse"`) |
| `start` | remove anything above the checkpoint (a batch that crashed halfway), drop anything buffered, then return the checkpoint. `None` = empty |
| `on_ledger` | look at one ledger and buffer what it needs. Sync, so it's cheap to call for every ledger |
| `commit` | store the buffer, then move the checkpoint to `up_to`. The checkpoint goes **last** |

## What a plugin gets

| Argument | What |
|---|---|
| `meta` | the raw ledger, for anything `Rows` doesn't have |
| `rows` | that ledger's rows ([rows.md](rows.md)), already extracted. Built once, shared by every plugin |

The engine decides when to commit ([ingest.md](ingest.md)): every `batch_ledgers` ledgers, every ledger at the tip, and at the end of a range. Several plugins can run at once, each with its own checkpoint; a plugin only gets ledgers above its checkpoint.

## Writing one

```rust
use stellar_engine::{Plugin, Rows, async_trait};

#[async_trait]
impl Plugin for MyPlugin {
    fn name(&self) -> &str { "my_plugin" }
    async fn start(&mut self) -> Result<Option<u32>> { ... }
    fn on_ledger(&mut self, meta: &LedgerCloseMeta, rows: &Rows) -> Result<()> { ... }
    async fn commit(&mut self, up_to: u32) -> Result<()> { ... }
}
```

`async_trait` is re-exported, so no extra dependency is needed.

## Why it's exactly once

The checkpoint lives in the same store as the data, and only the checkpoint says what's stored.

| Crash happens… | Store has | On restart, `start`… |
|---|---|---|
| before `commit` | batches up to C | nothing to clean, resume at C + 1 |
| after the rows, before the checkpoint | batches up to C, plus part of the next | deletes rows above C, resume at C + 1 |
| after the checkpoint | batches up to the new C | nothing to clean |

No ledger is lost and none is stored twice. Ctrl+C is just another crash.

**One writer per plugin.** `start` deletes everything above the checkpoint, so two engines running the same plugin on the same store would delete each other's rows. Different plugins can share a store as long as their names differ.

## Plugins

| Plugin | Where |
|---|---|
| `ClickHousePlugin` | [clickhouse_plugin.md](clickhouse_plugin.md) |
| `MemoryPlugin` | tests only, in `src/plugin.rs`. Can be told to crash on the Nth commit, after the rows and before the checkpoint |

Prev: [rows.md](rows.md) · Next: [ingest.md](ingest.md)
