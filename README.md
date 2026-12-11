<p align="center"><img src="docs/images/banner.svg" alt="stellar-engine" width="100%"></p>

Replay every Stellar ledger since Soroban launched (Feb 2024), then keep up with new ledgers live.

- [x] Reads ledgers from the public data lake
- [x] Replays ledger ranges in parallel
- [x] Resumes from a checkpoint
- [x] Follows new ledgers as they close

## Structure

```
src/
├── lib.rs           exports
├── error.rs         what can fail
├── config.rs        reads .config.json
├── layout.rs        ledger → file path
├── decode.rs        file → ledgers
├── extract.rs       ledgers → plain structs
├── datalake.rs      downloads from S3
├── checkpoint.rs    last finished ledger
├── replay.rs        range → handler, in order
└── follow.rs        tip → handler, forever
examples/
├── fetch_batch.rs   time a real fetch
├── replay.rs        replay a range, resume after Ctrl+C
└── follow.rs        follow the tip, one line per ledger
tests/
├── decode_fixture.rs    offline, fixtures
├── extract_fixture.rs   offline, fixtures
├── datalake_live.rs     pubnet
├── replay_live.rs       pubnet
└── follow_live.rs       pubnet
docs/                one .md per src file and example, images/ for the banner
fixtures/            two real pubnet ledgers (protocol 29 and 20)
LICENSE-MIT
LICENSE-APACHE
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

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), your choice.
