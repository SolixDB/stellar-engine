use stellar_engine::clickhouse::{Client, RowOwned, RowWrite};
use stellar_engine::{
    ClickHouseSink, DataLake, EventRow, PUBNET_PASSPHRASE, PUBNET_URL, Rows, Sink, TransactionRow,
    decode_batch, ingest_range, network_id, transaction_count,
};

const FIXTURE: &[u8] = include_bytes!("../fixtures/FC18F2E8--65473815.xdr.zst");

fn client() -> Client {
    let url = std::env::var("CLICKHOUSE_URL").unwrap_or_else(|_| "http://localhost:8123".into());
    Client::default().with_url(url)
}

async fn fresh_sink(name: &str) -> ClickHouseSink {
    let database = format!("stellar_engine_test_{name}_{}", std::process::id());
    client()
        .query(&format!("DROP DATABASE IF EXISTS {database}"))
        .execute()
        .await
        .unwrap();
    ClickHouseSink::connect(client(), &database).await.unwrap()
}

async fn drop_database(sink: &ClickHouseSink) {
    let database = sink.client().database().unwrap().to_string();
    client()
        .query(&format!("DROP DATABASE {database}"))
        .execute()
        .await
        .unwrap();
}

fn fixture_rows() -> Rows {
    let batch = decode_batch(FIXTURE).unwrap();
    let mut rows = Rows::default();
    rows.add(&batch.ledger_close_metas[0], network_id(PUBNET_PASSPHRASE))
        .unwrap();
    rows
}

async fn insert<T: RowOwned + RowWrite>(sink: &ClickHouseSink, table: &str, rows: &[T]) {
    let mut insert = sink.client().insert::<T>(table).await.unwrap();
    for row in rows {
        insert.write(row).await.unwrap();
    }
    insert.end().await.unwrap();
}

async fn count(sink: &ClickHouseSink, table: &str) -> u64 {
    sink.client()
        .query(&format!("SELECT count() FROM {table}"))
        .fetch_one()
        .await
        .unwrap()
}

async fn counts(sink: &ClickHouseSink) -> [u64; 4] {
    [
        count(sink, "ledgers").await,
        count(sink, "transactions").await,
        count(sink, "operations").await,
        count(sink, "events").await,
    ]
}

#[tokio::test]
#[ignore = "needs clickhouse"]
async fn empty_database_has_no_checkpoint() {
    let mut sink = fresh_sink("empty").await;
    assert_eq!(sink.start().await.unwrap(), None);
    assert_eq!(counts(&sink).await, [0, 0, 0, 0]);
    drop_database(&sink).await;
}

#[tokio::test]
#[ignore = "needs clickhouse"]
async fn schema_can_be_created_twice() {
    let sink = fresh_sink("twice").await;
    let database = sink.client().database().unwrap().to_string();
    ClickHouseSink::connect(client(), &database).await.unwrap();
    drop_database(&sink).await;
}

#[tokio::test]
#[ignore = "needs clickhouse"]
async fn write_then_read_back() {
    let mut sink = fresh_sink("write").await;
    let rows = fixture_rows();
    sink.write(&rows, 65473815).await.unwrap();

    assert_eq!(sink.start().await.unwrap(), Some(65473815));
    assert_eq!(counts(&sink).await, [1, 154, 417, 310]);

    let txs: Vec<TransactionRow> = sink
        .client()
        .query("SELECT ?fields FROM transactions ORDER BY transaction_index")
        .fetch_all()
        .await
        .unwrap();
    assert_eq!(txs, rows.transactions);

    let events: Vec<EventRow> = sink
        .client()
        .query("SELECT ?fields FROM events ORDER BY transaction_index, event_index")
        .fetch_all()
        .await
        .unwrap();
    let mut expected = rows.events.clone();
    expected.sort_by_key(|e| (e.transaction_index, e.event_index));
    assert_eq!(events, expected);
    drop_database(&sink).await;
}

#[tokio::test]
#[ignore = "needs clickhouse"]
async fn start_deletes_rows_above_checkpoint() {
    let mut sink = fresh_sink("crash").await;
    let rows = fixture_rows();
    sink.write(&rows, 65473815).await.unwrap();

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
    insert(&sink, "ledgers", &crashed.ledgers).await;
    insert(&sink, "transactions", &crashed.transactions).await;
    insert(&sink, "events", &crashed.events).await;
    assert_eq!(counts(&sink).await, [2, 308, 417, 620]);

    let database = sink.client().database().unwrap().to_string();
    let mut restarted = ClickHouseSink::connect(client(), &database).await.unwrap();
    assert_eq!(restarted.start().await.unwrap(), Some(65473815));
    assert_eq!(counts(&restarted).await, [1, 154, 417, 310]);
    drop_database(&sink).await;
}

#[tokio::test]
#[ignore = "needs clickhouse and network"]
async fn ingest_matches_the_data_lake() {
    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE)
        .await
        .unwrap();
    let mut sink = fresh_sink("ingest").await;
    ingest_range(&lake, &mut sink, 65473815..=65473819, 4, 2)
        .await
        .unwrap();
    assert_eq!(sink.start().await.unwrap(), Some(65473819));

    let per_ledger: Vec<(u32, u64)> = sink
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

    ingest_range(&lake, &mut sink, 65473815..=65473819, 4, 2)
        .await
        .unwrap();
    assert_eq!(count(&sink, "ledgers").await, 5);
    drop_database(&sink).await;
}
