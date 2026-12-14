use stellar_engine::clickhouse::Client;
use stellar_engine::{
    ActivityRow, AddressIndexPlugin, ClickHousePlugin, DataLake, PUBNET_PASSPHRASE, PUBNET_URL,
    Plugin, Rows, addresses, decode_batch, ingest_range, network_id,
};
use stellar_xdr::LedgerCloseMeta;

const FIXTURE: &[u8] = include_bytes!("../fixtures/FC18F2E8--65473815.xdr.zst");

fn client() -> Client {
    let url = std::env::var("CLICKHOUSE_URL").unwrap_or_else(|_| "http://localhost:8123".into());
    Client::default().with_url(url)
}

fn database(name: &str) -> String {
    format!("stellar_engine_test_address_{name}_{}", std::process::id())
}

async fn fresh_plugin(name: &str) -> AddressIndexPlugin {
    let database = database(name);
    client()
        .query(&format!("DROP DATABASE IF EXISTS {database}"))
        .execute()
        .await
        .unwrap();
    AddressIndexPlugin::connect(client(), &database, network_id(PUBNET_PASSPHRASE))
        .await
        .unwrap()
}

async fn drop_database(plugin: &AddressIndexPlugin) {
    let database = plugin.client().database().unwrap().to_string();
    client()
        .query(&format!("DROP DATABASE {database}"))
        .execute()
        .await
        .unwrap();
}

fn fixture() -> (LedgerCloseMeta, Rows) {
    let meta = decode_batch(FIXTURE).unwrap().ledger_close_metas[0].clone();
    let mut rows = Rows::default();
    rows.add(&meta, network_id(PUBNET_PASSPHRASE)).unwrap();
    (meta, rows)
}

async fn stored(plugin: &AddressIndexPlugin) -> Vec<ActivityRow> {
    plugin
        .client()
        .query("SELECT ?fields FROM address_activity ORDER BY address, ledger_sequence, transaction_index, operation_index NULLS FIRST, role")
        .fetch_all()
        .await
        .unwrap()
}

async fn checkpoint(plugin: &AddressIndexPlugin, name: &str) -> Option<u32> {
    plugin
        .client()
        .query("SELECT maxOrNull(ledger_sequence) FROM checkpoint WHERE plugin = ?")
        .bind(name)
        .fetch_one()
        .await
        .unwrap()
}

#[tokio::test]
#[ignore = "needs clickhouse"]
async fn write_then_read_back() {
    let mut plugin = fresh_plugin("write").await;
    assert_eq!(plugin.start().await.unwrap(), None);

    let (meta, rows) = fixture();
    plugin.on_ledger(&meta, &rows).unwrap();
    plugin.commit(65473815).await.unwrap();
    assert_eq!(plugin.start().await.unwrap(), Some(65473815));

    let mut expected: Vec<ActivityRow> = addresses(&meta, &rows, network_id(PUBNET_PASSPHRASE))
        .unwrap()
        .into_iter()
        .map(|a| ActivityRow {
            address: a.address,
            ledger_sequence: a.ledger_sequence,
            transaction_index: a.transaction_index,
            operation_index: a.operation_index,
            role: a.role.as_str().to_string(),
        })
        .collect();
    expected.sort_by(|a, b| {
        (
            &a.address,
            a.ledger_sequence,
            a.transaction_index,
            a.operation_index,
            &a.role,
        )
            .cmp(&(
                &b.address,
                b.ledger_sequence,
                b.transaction_index,
                b.operation_index,
                &b.role,
            ))
    });
    assert!(!expected.is_empty());
    assert_eq!(stored(&plugin).await, expected);
    drop_database(&plugin).await;
}

#[tokio::test]
#[ignore = "needs clickhouse"]
async fn start_deletes_rows_above_checkpoint() {
    let mut plugin = fresh_plugin("crash").await;
    let (meta, rows) = fixture();
    plugin.on_ledger(&meta, &rows).unwrap();
    plugin.commit(65473815).await.unwrap();
    let committed = stored(&plugin).await;

    // A crash after the insert but before the checkpoint leaves rows for the next ledger.
    plugin
        .client()
        .query("INSERT INTO address_activity SELECT address, ledger_sequence + 1, transaction_index, operation_index, role FROM address_activity")
        .execute()
        .await
        .unwrap();
    assert_eq!(stored(&plugin).await.len(), committed.len() * 2);

    let database = plugin.client().database().unwrap().to_string();
    let mut restarted =
        AddressIndexPlugin::connect(client(), &database, network_id(PUBNET_PASSPHRASE))
            .await
            .unwrap();
    assert_eq!(restarted.start().await.unwrap(), Some(65473815));
    assert_eq!(stored(&restarted).await, committed);
    drop_database(&plugin).await;
}

#[tokio::test]
#[ignore = "needs clickhouse and network"]
async fn runs_next_to_clickhouse_plugin() {
    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE)
        .await
        .unwrap();
    let mut index = fresh_plugin("ingest").await;
    let database = index.client().database().unwrap().to_string();
    let mut tables = ClickHousePlugin::connect(client(), &database)
        .await
        .unwrap();
    ingest_range(
        &lake,
        &mut [&mut tables, &mut index],
        65473815..=65473819,
        4,
        2,
    )
    .await
    .unwrap();
    assert_eq!(checkpoint(&index, "address_index").await, Some(65473819));
    assert_eq!(checkpoint(&index, "clickhouse").await, Some(65473819));

    let ledgers: u64 = index
        .client()
        .query("SELECT uniqExact(ledger_sequence) FROM address_activity")
        .fetch_one()
        .await
        .unwrap();
    assert_eq!(ledgers, 5);

    // Re-running the range must not duplicate rows.
    let before = stored(&index).await.len();
    ingest_range(
        &lake,
        &mut [&mut tables, &mut index],
        65473815..=65473819,
        4,
        2,
    )
    .await
    .unwrap();
    assert_eq!(stored(&index).await.len(), before);
    drop_database(&index).await;
}
