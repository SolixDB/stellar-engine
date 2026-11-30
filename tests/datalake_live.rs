use stellar_engine::{
    DataLake, Error, PUBNET_PASSPHRASE, PUBNET_URL, ledger_sequence, transaction_count,
};

const FIXTURE: &[u8] = include_bytes!("../fixtures/FC18F2E8--65473815.xdr.zst");
const EARLY_FIXTURE: &[u8] = include_bytes!("../fixtures/FCF8DA7F--50800000.xdr.zst");

#[tokio::test]
#[ignore = "needs network"]
async fn reads_pubnet_config() {
    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE)
        .await
        .unwrap();
    assert_eq!(lake.config().ledgers_per_batch, 1);
    assert_eq!(lake.config().batches_per_partition, 64000);
}

#[tokio::test]
#[ignore = "needs network"]
async fn downloads_fixture_bytes() {
    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE)
        .await
        .unwrap();
    let bytes = lake.fetch_compressed(65473815).await.unwrap();
    assert_eq!(&bytes[..], FIXTURE);
}

#[tokio::test]
#[ignore = "needs network"]
async fn downloads_early_fixture_bytes() {
    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE)
        .await
        .unwrap();
    let bytes = lake.fetch_compressed(50800000).await.unwrap();
    assert_eq!(&bytes[..], EARLY_FIXTURE);
}

#[tokio::test]
#[ignore = "needs network"]
async fn fetches_and_decodes_batch() {
    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE)
        .await
        .unwrap();
    let batch = lake.fetch_batch(65473815).await.unwrap();
    let meta = &batch.ledger_close_metas[0];
    assert_eq!(ledger_sequence(meta), 65473815);
    assert_eq!(transaction_count(meta), 154);
}

#[tokio::test]
#[ignore = "needs network"]
async fn missing_ledger_is_not_found() {
    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE)
        .await
        .unwrap();
    let err = lake.fetch_batch(0).await.unwrap_err();
    assert!(matches!(err, Error::NotFound { .. }));
}
