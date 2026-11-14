# lib.rs

Exports the modules so users can write `stellar_engine::DataLakeConfig`.

```rust
pub mod config;
pub mod datalake;
pub mod decode;
pub mod error;
pub mod layout;

pub use config::DataLakeConfig;
pub use datalake::{DataLake, PUBNET_URL};
pub use decode::{decode_batch, decompress, ledger_sequence, parse, transaction_count};
pub use error::{Error, Result};
pub use layout::{batch_range, object_key};
```

Next: [error.md](error.md)
