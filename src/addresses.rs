use stellar_xdr::{FeeBumpTransactionInnerTx, LedgerCloseMeta, MuxedAccount, TransactionEnvelope};

use crate::error::Result;
use crate::extract::match_envelopes;
use crate::rows::{Rows, TransactionRow};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    TxSource,
    FeePayer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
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
    }
    Ok(found)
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
    fn plain_account_has_no_m_form() {
        assert_eq!(muxed(Some(&MuxedAccount::Ed25519(Uint256([7; 32])))), None);
    }
}
