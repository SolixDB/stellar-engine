# lib.rs

Exports the modules so users can write `stellar_engine::DataLakeConfig`.

```rust
pub mod checkpoint;
pub mod config;
pub mod datalake;
pub mod decode;
pub mod error;
pub mod extract;
pub mod follow;
pub mod layout;
pub mod replay;

pub use config::DataLakeConfig;
pub use datalake::{DataLake, PUBNET_PASSPHRASE, PUBNET_URL, Stats};
pub use decode::{decode_batch, decode_xdr, decompress, ledger_sequence, transaction_count};
pub use error::{Error, Result};
pub use extract::{
    Event, Ledger, Operation, Transaction, extract_events, extract_ledger, extract_operations,
    extract_transactions, match_envelopes, network_id,
};
pub use follow::follow;
pub use layout::{batch_range, object_key};
pub use replay::replay;
```

Next: [error.md](error.md)
