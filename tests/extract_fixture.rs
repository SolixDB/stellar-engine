use stellar_engine::{
    Error, PUBNET_PASSPHRASE, decode_batch, extract_ledger, match_envelopes, network_id,
};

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

#[test]
fn matches_every_result_to_its_envelope() {
    let batch = decode_batch(FIXTURE).unwrap();
    let envelopes =
        match_envelopes(&batch.ledger_close_metas[0], network_id(PUBNET_PASSPHRASE)).unwrap();
    assert_eq!(envelopes.len(), 154);
}

#[test]
fn wrong_passphrase_gives_missing_envelope() {
    let batch = decode_batch(FIXTURE).unwrap();
    let testnet = network_id("Test SDF Network ; September 2015");
    assert!(matches!(
        match_envelopes(&batch.ledger_close_metas[0], testnet),
        Err(Error::MissingEnvelope {
            ledger: 65473815,
            ..
        })
    ));
}
