<p align="center"><img src="docs/images/banner.svg" alt="stellar-engine" width="100%"></p>

Replay every Stellar ledger since Soroban launched (Feb 2024), then keep up with new ledgers live.

Each ledger goes to plugins: write your own indexer as one, or use the built-in ClickHouse plugin.

## Structure

```
src/
├── lib.rs           exports
├── error.rs         what can fail
├── config.rs        reads .config.json
├── layout.rs        ledger → file path
├── decode.rs        file → ledgers
├── extract.rs       ledgers → plain structs
├── scval.rs         Soroban values → readable JSON
├── datalake.rs      downloads from S3
├── checkpoint.rs    last finished ledger
├── replay.rs        range → handler, in order
├── follow.rs        tip → handler, forever
├── rows.rs          ledgers → table rows
├── plugin.rs        what runs on each ledger
├── ingest.rs        range or tip → rows → plugin, in batches
├── clickhouse_plugin.rs  ClickHouse tables + exactly-once writes
├── addresses.rs     ledger → every address it touched, with a role
├── address_index_plugin.rs  address_activity table
└── schema.sql       ClickHouse tables
examples/
├── fetch_batch.rs   time a real fetch
├── replay.rs        replay a range, resume after Ctrl+C
├── follow.rs        follow the tip, one line per ledger
├── ingest.rs        store a range or the tip in ClickHouse
├── protocols.rs     first ledger of each protocol version
├── bench.rs         time each stage of storing a range
└── measure.rs       size a range for the archive format
tests/
├── common/mod.rs        shared fixtures + ClickHouse helpers
├── decode_fixture.rs    offline, fixtures
├── extract_fixture.rs   offline, fixtures
├── datalake_live.rs     pubnet
├── replay_live.rs       pubnet
├── follow_live.rs       pubnet
├── address_fixture.rs   offline, fixtures
├── clickhouse_live.rs   local ClickHouse (+ pubnet)
└── address_index_live.rs  local ClickHouse (+ pubnet)
docs/                one .md per src file and example, images/ for the banner
fixtures/            two real pubnet ledgers (protocol 29 and 20), archive/ golden files
LICENSE-MIT
LICENSE-APACHE
```

## Docs

Start at [docs/lib.md](docs/lib.md). The archive format (chunk files and indexes) is specified in [docs/archive-format.md](docs/archive-format.md).

## Run

```bash
cargo test                # offline
cargo test -- --ignored   # against pubnet and a local ClickHouse

cargo run --release --example fetch_batch -- 65474600 20
cargo run --release --example replay -- 65473815 65474314 32
cargo run --release --example follow -- 65822100
cargo run --release --example protocols -- 65874000

# ClickHouse: brew install --cask clickhouse
mkdir -p .clickhouse && (cd .clickhouse && clickhouse server)   # separate terminal
cargo run --release --example ingest -- range 65473815 65474814
cargo run --release --example ingest -- follow 65822100
cargo run --release --example bench -- 65473815 65474814
```

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), your choice.
