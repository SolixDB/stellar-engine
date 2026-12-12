use stellar_engine::clickhouse::{Client, RowOwned, RowWrite};
use stellar_engine::{
    ClickHousePlugin, DataLake, EventRow, PUBNET_PASSPHRASE, PUBNET_URL, Plugin, Rows,
    TransactionRow, decode_batch, ingest_range, network_id, transaction_count,
};
use stellar_xdr::LedgerCloseMeta;

const FIXTURE: &[u8] = include_bytes!("../fixtures/FC18F2E8--65473815.xdr.zst");

fn client() -> Client {
    let url = std::env::var("CLICKHOUSE_URL").unwrap_or_else(|_| "http://localhost:8123".into());
    Client::default().with_url(url)
}

async fn fresh_plugin(name: &str) -> ClickHousePlugin {
    let database = format!("stellar_engine_test_{name}_{}", std::process::id());
    client()
        .query(&format!("DROP DATABASE IF EXISTS {database}"))
        .execute()
        .await
        .unwrap();
    ClickHousePlugin::connect(client(), &database)
        .await
        .unwrap()
}

async fn drop_database(plugin: &ClickHousePlugin) {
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

async fn store_fixture(plugin: &mut ClickHousePlugin) -> Rows {
    let (meta, rows) = fixture();
    plugin.on_ledger(&meta, &rows).unwrap();
    plugin.commit(65473815).await.unwrap();
    rows
}

async fn insert<T: RowOwned + RowWrite>(plugin: &ClickHousePlugin, table: &str, rows: &[T]) {
    let mut insert = plugin.client().insert::<T>(table).await.unwrap();
    for row in rows {
        insert.write(row).await.unwrap();
    }
    insert.end().await.unwrap();
}

async fn count(plugin: &ClickHousePlugin, table: &str) -> u64 {
    plugin
        .client()
        .query(&format!("SELECT count() FROM {table}"))
        .fetch_one()
        .await
        .unwrap()
}

async fn counts(plugin: &ClickHousePlugin) -> [u64; 4] {
    [
        count(plugin, "ledgers").await,
        count(plugin, "transactions").await,
        count(plugin, "operations").await,
        count(plugin, "events").await,
    ]
}

#[tokio::test]
#[ignore = "needs clickhouse"]
async fn empty_database_has_no_checkpoint() {
    let mut plugin = fresh_plugin("empty").await;
    assert_eq!(plugin.start().await.unwrap(), None);
    assert_eq!(counts(&plugin).await, [0, 0, 0, 0]);
    drop_database(&plugin).await;
}

#[tokio::test]
#[ignore = "needs clickhouse"]
async fn schema_can_be_created_twice() {
    let plugin = fresh_plugin("twice").await;
    let database = plugin.client().database().unwrap().to_string();
    ClickHousePlugin::connect(client(), &database)
        .await
        .unwrap();
    drop_database(&plugin).await;
}

#[tokio::test]
#[ignore = "needs clickhouse"]
async fn checkpoint_is_per_plugin() {
    let mut plugin = fresh_plugin("per_plugin").await;
    plugin
        .client()
        .query("INSERT INTO checkpoint (plugin, ledger_sequence) VALUES ('other', 99999999)")
        .execute()
        .await
        .unwrap();
    assert_eq!(plugin.start().await.unwrap(), None);

    store_fixture(&mut plugin).await;
    assert_eq!(plugin.start().await.unwrap(), Some(65473815));
    let other: Option<u32> = plugin
        .client()
        .query("SELECT maxOrNull(ledger_sequence) FROM checkpoint WHERE plugin = 'other'")
        .fetch_one()
        .await
        .unwrap();
    assert_eq!(other, Some(99999999));
    drop_database(&plugin).await;
}

#[tokio::test]
#[ignore = "needs clickhouse"]
async fn write_then_read_back() {
    let mut plugin = fresh_plugin("write").await;
    let rows = store_fixture(&mut plugin).await;

    assert_eq!(plugin.start().await.unwrap(), Some(65473815));
    assert_eq!(counts(&plugin).await, [1, 154, 417, 310]);

    let txs: Vec<TransactionRow> = plugin
        .client()
        .query("SELECT ?fields FROM transactions ORDER BY transaction_index")
        .fetch_all()
        .await
        .unwrap();
    assert_eq!(txs, rows.transactions);

    let events: Vec<EventRow> = plugin
        .client()
        .query("SELECT ?fields FROM events ORDER BY transaction_index, event_index")
        .fetch_all()
        .await
        .unwrap();
    let mut expected = rows.events.clone();
    expected.sort_by_key(|e| (e.transaction_index, e.event_index));
    assert_eq!(events, expected);
    drop_database(&plugin).await;
}

#[tokio::test]
#[ignore = "needs clickhouse"]
async fn start_deletes_rows_above_checkpoint() {
    let mut plugin = fresh_plugin("crash").await;
    let rows = store_fixture(&mut plugin).await;

    let mut crashed = rows.clone();
    for row in &mut crashed.ledgers {
        row.ledger_sequence += 1;
    }
    for row in &mut crashed.transactions {
        row.ledger_sequence += 1;
    }
    for row in &mut crashed.events {
        row.ledger_sequence += 1;
    }
    insert(&plugin, "ledgers", &crashed.ledgers).await;
    insert(&plugin, "transactions", &crashed.transactions).await;
    insert(&plugin, "events", &crashed.events).await;
    assert_eq!(counts(&plugin).await, [2, 308, 417, 620]);

    let database = plugin.client().database().unwrap().to_string();
    let mut restarted = ClickHousePlugin::connect(client(), &database)
        .await
        .unwrap();
    assert_eq!(restarted.start().await.unwrap(), Some(65473815));
    assert_eq!(counts(&restarted).await, [1, 154, 417, 310]);
    drop_database(&plugin).await;
}

#[tokio::test]
#[ignore = "needs clickhouse and network"]
async fn ingest_matches_the_data_lake() {
    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE)
        .await
        .unwrap();
    let mut plugin = fresh_plugin("ingest").await;
    ingest_range(&lake, &mut [&mut plugin], 65473815..=65473819, 4, 2)
        .await
        .unwrap();
    assert_eq!(plugin.start().await.unwrap(), Some(65473819));

    let per_ledger: Vec<(u32, u64)> = plugin
        .client()
        .query("SELECT ledger_sequence, count() FROM transactions GROUP BY ledger_sequence ORDER BY ledger_sequence")
        .fetch_all()
        .await
        .unwrap();
    let mut expected = Vec::new();
    for seq in 65473815..=65473819 {
        let batch = lake.fetch_batch(seq).await.unwrap();
        expected.push((seq, transaction_count(&batch.ledger_close_metas[0]) as u64));
    }
    assert_eq!(per_ledger, expected);

    ingest_range(&lake, &mut [&mut plugin], 65473815..=65473819, 4, 2)
        .await
        .unwrap();
    assert_eq!(count(&plugin, "ledgers").await, 5);
    drop_database(&plugin).await;
}
