#![allow(dead_code)]

use std::path::PathBuf;

use stellar_engine::clickhouse::Client;
use stellar_engine::{PUBNET_PASSPHRASE, Rows, decode_batch, network_id};
use stellar_xdr::LedgerCloseMeta;

pub const FIXTURE: &[u8] = include_bytes!("../../fixtures/FC18F2E8--65473815.xdr.zst");
pub const EARLY_FIXTURE: &[u8] = include_bytes!("../../fixtures/FCF8DA7F--50800000.xdr.zst");

pub fn fixture() -> (LedgerCloseMeta, Rows) {
    let meta = decode_batch(FIXTURE).unwrap().ledger_close_metas[0].clone();
    let mut rows = Rows::default();
    rows.add(&meta, network_id(PUBNET_PASSPHRASE)).unwrap();
    (meta, rows)
}

pub fn temp_checkpoint(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("stellar-engine-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

pub fn client() -> Client {
    let url = std::env::var("CLICKHOUSE_URL").unwrap_or_else(|_| "http://localhost:8123".into());
    Client::default().with_url(url)
}

/// An empty, uniquely named database; the plugin's `connect` creates it.
pub async fn fresh_database(name: &str) -> String {
    let database = format!("stellar_engine_test_{name}_{}", std::process::id());
    client()
        .query(&format!("DROP DATABASE IF EXISTS {database}"))
        .execute()
        .await
        .unwrap();
    database
}

pub async fn drop_database(bound: &Client) {
    let database = bound.database().unwrap();
    client()
        .query(&format!("DROP DATABASE {database}"))
        .execute()
        .await
        .unwrap();
}
