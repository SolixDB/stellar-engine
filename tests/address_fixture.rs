use std::collections::HashSet;

use stellar_engine::{
    AddressRow, PUBNET_PASSPHRASE, Role, Rows, addresses, decode_batch, match_envelopes, network_id,
};
use stellar_xdr::TransactionEnvelope;

const FIXTURE: &[u8] = include_bytes!("../fixtures/FC18F2E8--65473815.xdr.zst");
const EARLY_FIXTURE: &[u8] = include_bytes!("../fixtures/FCF8DA7F--50800000.xdr.zst");

#[test]
fn every_transaction_has_a_tx_source() {
    let network = network_id(PUBNET_PASSPHRASE);
    for fixture in [FIXTURE, EARLY_FIXTURE] {
        for meta in &decode_batch(fixture).unwrap().ledger_close_metas {
            let mut rows = Rows::default();
            rows.add(meta, network).unwrap();
            let found = addresses(meta, &rows, network).unwrap();
            let sourced: HashSet<u32> = found
                .iter()
                .filter(|a| a.role == Role::TxSource)
                .map(|a| a.transaction_index)
                .collect();
            assert_eq!(sourced.len(), rows.transactions.len());
        }
    }
}

#[test]
fn fee_bump_gives_separate_fee_payer() {
    let network = network_id(PUBNET_PASSPHRASE);
    let meta = &decode_batch(FIXTURE).unwrap().ledger_close_metas[0];
    let mut rows = Rows::default();
    rows.add(meta, network).unwrap();
    let found: Vec<AddressRow> = addresses(meta, &rows, network)
        .unwrap()
        .into_iter()
        .filter(|a| a.transaction_index == 13 && matches!(a.role, Role::TxSource | Role::FeePayer))
        .collect();
    assert_eq!(
        found,
        vec![
            AddressRow {
                address: "GCCJ2R7FNCZAUL27EPXCUSKWGU5VXIYBTKRFGF5LUUW6REHWPBGDMOUY".into(),
                ledger_sequence: 65473815,
                transaction_index: 13,
                operation_index: None,
                role: Role::TxSource,
            },
            AddressRow {
                address: "GBMUZ7DCFWJ47CI2FGFR4NIVSZNPPZENJJWNG7THSRWQWFZVNUNZJTR4".into(),
                ledger_sequence: 65473815,
                transaction_index: 13,
                operation_index: None,
                role: Role::FeePayer,
            },
        ]
    );
}

#[test]
fn fee_payer_only_on_fee_bumps() {
    let network = network_id(PUBNET_PASSPHRASE);
    let meta = &decode_batch(FIXTURE).unwrap().ledger_close_metas[0];
    let mut rows = Rows::default();
    rows.add(meta, network).unwrap();
    let fee_bumps = match_envelopes(meta, network)
        .unwrap()
        .iter()
        .filter(|e| matches!(e, TransactionEnvelope::TxFeeBump(_)))
        .count();
    let payers = addresses(meta, &rows, network)
        .unwrap()
        .iter()
        .filter(|a| a.role == Role::FeePayer && a.address.starts_with('G'))
        .count();
    assert!(fee_bumps > 0);
    assert_eq!(payers, fee_bumps);
}

#[test]
fn soroban_ledger_has_every_role_without_duplicates() {
    let network = network_id(PUBNET_PASSPHRASE);
    let meta = &decode_batch(FIXTURE).unwrap().ledger_close_metas[0];
    let mut rows = Rows::default();
    rows.add(meta, network).unwrap();
    let found = addresses(meta, &rows, network).unwrap();

    let roles: HashSet<Role> = found.iter().map(|a| a.role).collect();
    assert_eq!(roles.len(), 6, "missing a role: {roles:?}");

    // One Soroban tx carries its source, op source, contract and event-topic addresses together.
    let soroban = [
        Role::TxSource,
        Role::OpSource,
        Role::InvokedContract,
        Role::EventTopic,
    ];
    assert!(
        rows.transactions
            .iter()
            .any(|tx| soroban.iter().all(|role| found
                .iter()
                .any(|a| a.transaction_index == tx.transaction_index && a.role == *role)))
    );

    let unique: HashSet<_> = found
        .iter()
        .map(|a| (&a.address, a.transaction_index, a.operation_index, a.role))
        .collect();
    assert_eq!(unique.len(), found.len());
    assert!(found.iter().all(|a| a.ledger_sequence == 65473815));
}
