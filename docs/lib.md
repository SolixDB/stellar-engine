# lib.rs

Re-exports everything at the top, so users write `stellar_engine::DataLakeConfig`. Modules are private except `checkpoint` (its `load`/`save` are called as `checkpoint::load`).

```rust
mod address_index_plugin;
mod addresses;
pub mod checkpoint;
mod clickhouse_plugin;
mod config;
mod datalake;
mod decode;
mod error;
mod extract;
mod follow;
mod ingest;
mod layout;
mod plugin;
mod replay;
mod rows;
mod scval;

pub use address_index_plugin::{ActivityRow, AddressIndexPlugin};
pub use addresses::{AddressRow, Role, addresses};
pub use async_trait::async_trait;
pub use clickhouse;
pub use clickhouse_plugin::ClickHousePlugin;
pub use config::DataLakeConfig;
pub use datalake::{DataLake, PUBNET_PASSPHRASE, PUBNET_URL, Stats};
pub use decode::{decode_batch, decode_xdr, decompress, ledger_sequence, transaction_count};
pub use error::{Error, Result};
pub use extract::{
    Event, Ledger, Operation, Transaction, extract_events, extract_ledger, extract_operations,
    extract_transactions, match_envelopes, network_id,
};
pub use follow::follow;
pub use ingest::{BATCH_LEDGERS, ingest_follow, ingest_range};
pub use layout::{batch_range, object_key};
pub use plugin::Plugin;
pub use replay::replay;
pub use rows::{EventRow, LedgerRow, OperationRow, Rows, TransactionRow};
pub use scval::{readable, to_readable_json};
```

Next: [error.md](error.md)
