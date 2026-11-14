use stellar_engine::{Error, decode_batch, ledger_sequence, transaction_count};
use stellar_xdr::LedgerCloseMeta;

const FIXTURE: &[u8] = include_bytes!("../fixtures/FC18F2E8--65473815.xdr.zst");

#[test]
fn decodes_fixture() {
    let batch = decode_batch(FIXTURE).unwrap();
    assert_eq!(batch.start_sequence, 65473815);
    assert_eq!(batch.end_sequence, 65473815);
    assert_eq!(batch.ledger_close_metas.len(), 1);

    let meta = &batch.ledger_close_metas[0];
    assert!(matches!(meta, LedgerCloseMeta::V2(_)));
    assert_eq!(ledger_sequence(meta), 65473815);
    assert_eq!(transaction_count(meta), 154);
}

#[test]
fn rejects_corrupt_zstd() {
    assert!(matches!(
        decode_batch(b"not zstd"),
        Err(Error::Decompress(_))
    ));
}

#[test]
fn rejects_bad_xdr() {
    let compressed = zstd::encode_all(&[0u8; 3][..], 0).unwrap();
    assert!(matches!(decode_batch(&compressed), Err(Error::Xdr(_))));
}

#[test]
fn rejects_truncated_file() {
    let half = &FIXTURE[..FIXTURE.len() / 2];
    assert!(decode_batch(half).is_err());
}
