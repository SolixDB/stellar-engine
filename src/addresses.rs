use std::collections::HashSet;
use std::str::FromStr;

use stellar_xdr::{
    Claimant, FeeBumpTransactionInnerTx, HostFunction, LedgerCloseMeta, MuxedAccount,
    OperationBody, ScAddress, TransactionEnvelope,
};

use crate::error::Result;
use crate::extract::{base_address, match_envelopes, operations_of};
use crate::rows::{Rows, TransactionRow};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    TxSource,
    FeePayer,
    OpSource,
    Destination,
    InvokedContract,
    EventTopic,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::TxSource => "tx_source",
            Role::FeePayer => "fee_payer",
            Role::OpSource => "op_source",
            Role::Destination => "destination",
            Role::InvokedContract => "invoked_contract",
            Role::EventTopic => "event_topic",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AddressRow {
    pub address: String,
    pub ledger_sequence: u32,
    pub transaction_index: u32,
    pub operation_index: Option<u32>,
    pub role: Role,
}

/// Every address one ledger touches, with its role. `rows` must hold only this ledger.
pub fn addresses(
    meta: &LedgerCloseMeta,
    rows: &Rows,
    network_id: [u8; 32],
) -> Result<Vec<AddressRow>> {
    let envelopes = match_envelopes(meta, network_id)?;
    let mut found = Vec::new();
    for (tx, envelope) in rows.transactions.iter().zip(envelopes) {
        let (source, fee_source) = match envelope {
            TransactionEnvelope::TxV0(_) => (None, None),
            TransactionEnvelope::Tx(e) => (Some(&e.tx.source_account), None),
            TransactionEnvelope::TxFeeBump(e) => {
                let FeeBumpTransactionInnerTx::Tx(inner) = &e.tx.inner_tx;
                (Some(&inner.tx.source_account), Some(&e.tx.fee_source))
            }
        };
        found.push(row(tx, tx.source_account.clone(), Role::TxSource));
        found.extend(muxed(source).map(|m| row(tx, m, Role::TxSource)));
        if fee_source.is_some() {
            found.push(row(tx, tx.fee_account.clone(), Role::FeePayer));
            found.extend(muxed(fee_source).map(|m| row(tx, m, Role::FeePayer)));
        }
        for (op, i) in operations_of(envelope).iter().zip(1..) {
            for account in destinations(&op.body) {
                found.push(op_row(tx, i, base_address(&account), Role::Destination));
                found.extend(muxed(Some(&account)).map(|m| op_row(tx, i, m, Role::Destination)));
            }
            if let OperationBody::InvokeHostFunction(f) = &op.body
                && let HostFunction::InvokeContract(args) = &f.host_function
            {
                let contract = args.contract_address.to_string();
                found.push(op_row(tx, i, contract, Role::InvokedContract));
            }
        }
    }
    let ledger_sequence = rows.ledgers.first().map_or(0, |l| l.ledger_sequence);
    for op in &rows.operations {
        found.push(AddressRow {
            address: op.source_account.clone(),
            ledger_sequence,
            transaction_index: op.transaction_index,
            operation_index: Some(op.operation_index),
            role: Role::OpSource,
        });
    }
    for event in &rows.events {
        for topic in event.topics.iter().filter_map(|t| topic_address(t)) {
            found.push(AddressRow {
                address: topic,
                ledger_sequence,
                transaction_index: event.transaction_index,
                operation_index: event.operation_index,
                role: Role::EventTopic,
            });
        }
    }
    let mut seen = HashSet::new();
    found.retain(|r| seen.insert(r.clone()));
    Ok(found)
}

/// Accounts an operation sends value or rights to.
fn destinations(body: &OperationBody) -> Vec<MuxedAccount> {
    match body {
        OperationBody::Payment(p) => vec![p.destination.clone()],
        OperationBody::PathPaymentStrictReceive(p) => vec![p.destination.clone()],
        OperationBody::PathPaymentStrictSend(p) => vec![p.destination.clone()],
        OperationBody::AccountMerge(to) => vec![to.clone()],
        OperationBody::CreateAccount(c) => vec![plain(&c.destination)],
        OperationBody::CreateClaimableBalance(c) => c
            .claimants
            .iter()
            .map(|Claimant::ClaimantTypeV0(v)| plain(&v.destination))
            .collect(),
        _ => Vec::new(),
    }
}

fn plain(account: &stellar_xdr::AccountId) -> MuxedAccount {
    let stellar_xdr::PublicKey::PublicKeyTypeEd25519(key) = &account.0;
    MuxedAccount::Ed25519(key.clone())
}

/// A G…/C… strkey from a readable-JSON event topic, if the topic is one.
fn topic_address(topic: &str) -> Option<String> {
    let s: String = serde_json::from_str(topic).ok()?;
    let is_address = (s.starts_with('G') || s.starts_with('C')) && ScAddress::from_str(&s).is_ok();
    is_address.then_some(s)
}

fn op_row(tx: &TransactionRow, operation_index: u32, address: String, role: Role) -> AddressRow {
    AddressRow {
        operation_index: Some(operation_index),
        ..row(tx, address, role)
    }
}

fn row(tx: &TransactionRow, address: String, role: Role) -> AddressRow {
    AddressRow {
        address,
        ledger_sequence: tx.ledger_sequence,
        transaction_index: tx.transaction_index,
        operation_index: None,
        role,
    }
}

/// The M… form, if the account is muxed. Its G… base is emitted separately.
fn muxed(account: Option<&MuxedAccount>) -> Option<String> {
    match account? {
        m @ MuxedAccount::MuxedEd25519(_) => Some(m.to_string()),
        MuxedAccount::Ed25519(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stellar_xdr::{MuxedAccountMed25519, Uint256};

    #[test]
    fn muxed_account_keeps_m_form() {
        let account = MuxedAccount::MuxedEd25519(MuxedAccountMed25519 {
            id: 42,
            ed25519: Uint256([7; 32]),
        });
        assert!(muxed(Some(&account)).unwrap().starts_with('M'));
    }

    #[test]
    fn only_strkey_topics_are_addresses() {
        let g = "GC5RKBYCJELS3G7G5NIQE5PHFGCHAN2BEAVDN4VX77WDJMNQH2K2QM6P";
        assert_eq!(topic_address(&format!(r#""{g}""#)), Some(g.into()));
        assert_eq!(topic_address(r#""transfer""#), None);
        assert_eq!(topic_address(r#""GARBAGE""#), None);
        assert_eq!(topic_address(r#"["Balance","1"]"#), None);
    }

    #[test]
    fn plain_account_has_no_m_form() {
        assert_eq!(muxed(Some(&MuxedAccount::Ed25519(Uint256([7; 32])))), None);
    }
}
