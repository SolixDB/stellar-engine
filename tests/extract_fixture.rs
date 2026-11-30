use stellar_engine::{
    Error, Operation, PUBNET_PASSPHRASE, Transaction, decode_batch, extract_ledger,
    extract_operations, extract_transactions, match_envelopes, network_id,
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

#[test]
fn operation_counts_add_up() {
    let batch = decode_batch(FIXTURE).unwrap();
    let ops =
        extract_operations(&batch.ledger_close_metas[0], network_id(PUBNET_PASSPHRASE)).unwrap();
    assert_eq!(ops.len(), 417);
    assert_eq!(
        ops.iter().filter(|o| o.kind == "ManageSellOffer").count(),
        151
    );
    assert_eq!(
        ops.iter()
            .filter(|o| o.kind == "InvokeHostFunction")
            .count(),
        4
    );
    for pair in ops.windows(2) {
        let next = if pair[1].transaction_index == pair[0].transaction_index {
            pair[0].index + 1
        } else {
            1
        };
        assert_eq!(pair[1].index, next);
    }
}

#[test]
fn operation_source_falls_back_to_transaction() {
    let batch = decode_batch(FIXTURE).unwrap();
    let ops =
        extract_operations(&batch.ledger_close_metas[0], network_id(PUBNET_PASSPHRASE)).unwrap();
    let find = |tx, op| {
        ops.iter()
            .find(|o| o.transaction_index == tx && o.index == op)
            .unwrap()
    };
    assert_eq!(
        find(1, 1).source_account,
        "GC5RKBYCJELS3G7G5NIQE5PHFGCHAN2BEAVDN4VX77WDJMNQH2K2QM6P"
    );
    assert_eq!(
        find(6, 1).source_account,
        "GCEETSI6ZGG3CS37YUFAUKCCJSCOILXL43JOJVZ435KBJ5NICDYY4EMP"
    );
}

#[test]
fn successful_transactions_have_operation_results() {
    let batch = decode_batch(FIXTURE).unwrap();
    let meta = &batch.ledger_close_metas[0];
    let txs = extract_transactions(meta, network_id(PUBNET_PASSPHRASE)).unwrap();
    let ops = extract_operations(meta, network_id(PUBNET_PASSPHRASE)).unwrap();
    let successful = |o: &&Operation| txs[o.transaction_index as usize - 1].successful;
    assert!(ops.iter().filter(successful).all(|o| o.result.is_some()));
    assert_eq!(ops.iter().filter(successful).count(), 274);
}
