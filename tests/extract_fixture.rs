use stellar_engine::{decode_batch, extract_ledger};

const FIXTURE: &[u8] = include_bytes!("../fixtures/FC18F2E8--65473815.xdr.zst");

#[test]
fn extracts_ledger_header() {
    let batch = decode_batch(FIXTURE).unwrap();
    let ledger = extract_ledger(&batch.ledger_close_metas[0]);
    assert_eq!(ledger.sequence, 65473815);
    assert_eq!(
        ledger.hash,
        "eee3c8478732ea8373782f66cff0214de58a2b43d6bbab161b2f5086252db6b6"
    );
    assert_eq!(ledger.close_time, 1794655117);
    assert_eq!(ledger.protocol_version, 29);
}
