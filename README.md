<p align="center"><img src="docs/images/banner.svg" alt="stellar-engine" width="100%"></p>

Replay every Stellar ledger since Soroban launched (Feb 2024), then keep up with new ledgers live.

- [x] Reads ledgers from the public data lake
- [x] Replays ledger ranges in parallel
- [x] Resumes from a checkpoint
- [x] Follows new ledgers as they close

## Structure

```
src/
├── lib.rs        exports
├── error.rs      what can fail
├── config.rs     reads .config.json
├── layout.rs     ledger → file path
├── decode.rs     file → ledgers
├── extract.rs    ledgers → plain structs
├── datalake.rs   downloads from S3
├── checkpoint.rs last finished ledger
├── replay.rs     range → handler, in order
└── follow.rs     tip → handler, forever
examples/         fetch_batch: time a real fetch
                  replay: replay a range, resume after Ctrl+C
                  follow: follow the tip, one line per ledger
tests/            fixture + live pubnet tests
docs/             one .md per src file
fixtures/         two real pubnet ledgers (protocol 29 and 20)
```

## Docs

Start at [docs/lib.md](docs/lib.md).

## Run

```bash
cargo test                # offline
cargo test -- --ignored   # against pubnet

cargo run --release --example fetch_batch -- 65474600 20
cargo run --release --example replay -- 65473815 65474314 32
cargo run --release --example follow -- 65822100
```
