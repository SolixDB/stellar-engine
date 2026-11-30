use stellar_engine::{
    Error, PUBNET_PASSPHRASE, Transaction, decode_batch, extract_ledger, extract_transactions,
    match_envelopes, network_id,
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

#[test]
fn extracts_transactions() {
    let batch = decode_batch(FIXTURE).unwrap();
    let txs =
        extract_transactions(&batch.ledger_close_metas[0], network_id(PUBNET_PASSPHRASE)).unwrap();
    assert_eq!(txs.len(), 154);
    assert_eq!(txs.iter().filter(|t| t.successful).count(), 120);
    assert_eq!(txs.iter().filter(|t| !t.successful).count(), 34);
}

#[test]
fn fee_bump_uses_inner_source() {
    let batch = decode_batch(FIXTURE).unwrap();
    let txs =
        extract_transactions(&batch.ledger_close_metas[0], network_id(PUBNET_PASSPHRASE)).unwrap();
    assert_eq!(
        txs[12],
        Transaction {
            hash: "41ffd050b96bf48ed66aba5b6d61ec62c369ee4e24f0d79a2de3355f2622624b".into(),
            index: 13,
            source_account: "GCCJ2R7FNCZAUL27EPXCUSKWGU5VXIYBTKRFGF5LUUW6REHWPBGDMOUY".into(),
            fee_account: "GBMUZ7DCFWJ47CI2FGFR4NIVSZNPPZENJJWNG7THSRWQWFZVNUNZJTR4".into(),
            fee_charged: 1000,
            successful: true,
            result_code: 1,
        }
    );
}
