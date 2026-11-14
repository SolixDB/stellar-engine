# lib.rs

Exports the modules so users can write `stellar_engine::DataLakeConfig`.

```rust
pub mod config;
pub mod error;
pub mod layout;

pub use config::DataLakeConfig;
pub use error::{Error, Result};
pub use layout::{batch_range, object_key};
```

Next: [error.md](error.md)
