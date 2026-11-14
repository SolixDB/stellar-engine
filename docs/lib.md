# lib.rs

Exports the modules so users can write `stellar_engine::DataLakeConfig`.

```rust
pub mod config;
pub mod error;

pub use config::DataLakeConfig;
pub use error::{Error, Result};
```

Next: [error.md](error.md)
