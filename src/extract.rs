use std::collections::HashMap;

use serde::Serialize;
use sha2::{Digest, Sha256};
use stellar_xdr::{
    FeeBumpTransactionInnerTx, GeneralizedTransactionSet, InnerTransactionResultResult,
    LedgerCloseMeta, MuxedAccount, Operation as XdrOperation, OperationResult, TransactionEnvelope,
    TransactionPhase, TransactionResultPair, TransactionResultResult, TxSetComponent,
};

use crate::decode::header;
use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ledger {
    pub sequence: u32,
    pub hash: String,
    pub close_time: u64,
    pub protocol_version: u32,
}

pub fn extract_ledger(meta: &LedgerCloseMeta) -> Ledger {
    let entry = header(meta);
    Ledger {
        sequence: entry.header.ledger_seq,
        hash: entry.hash.to_string(),
        close_time: entry.header.scp_value.close_time.0,
        protocol_version: entry.header.ledger_version,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    pub hash: String,
    pub index: u32,
    pub source_account: String,
    pub fee_account: String,
    pub fee_charged: i64,
    pub successful: bool,
    pub result_code: i32,
}

pub fn extract_transactions(
    meta: &LedgerCloseMeta,
    network_id: [u8; 32],
) -> Result<Vec<Transaction>> {
    let envelopes = match_envelopes(meta, network_id)?;
    Ok(results(meta)
        .into_iter()
        .zip(envelopes)
        .zip(1..)
        .map(|((pair, envelope), index)| {
            let (source_account, fee_account) = accounts(envelope);
            let result = &pair.result.result;
            Transaction {
                hash: pair.transaction_hash.to_string(),
                index,
                source_account,
                fee_account,
                fee_charged: pair.result.fee_charged,
                successful: matches!(
                    result,
                    TransactionResultResult::TxSuccess(_)
                        | TransactionResultResult::TxFeeBumpInnerSuccess(_)
                ),
                result_code: result.discriminant() as i32,
            }
        })
        .collect())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    pub transaction_index: u32,
    pub index: u32,
    pub source_account: String,
    pub kind: String,
    pub body: String,
    pub result: Option<String>,
}

pub fn extract_operations(meta: &LedgerCloseMeta, network_id: [u8; 32]) -> Result<Vec<Operation>> {
    let envelopes = match_envelopes(meta, network_id)?;
    let mut operations = Vec::new();
    for ((pair, envelope), transaction_index) in results(meta).into_iter().zip(envelopes).zip(1..) {
        let (tx_source, _) = accounts(envelope);
        let results = operation_results(&pair.result.result);
        for (i, op) in operations_of(envelope).iter().enumerate() {
            operations.push(Operation {
                transaction_index,
                index: i as u32 + 1,
                source_account: op
                    .source_account
                    .as_ref()
                    .map_or_else(|| tx_source.clone(), base_address),
                kind: op.body.name().to_string(),
                body: to_json(&op.body)?,
                result: results.and_then(|r| r.get(i)).map(to_json).transpose()?,
            });
        }
    }
    Ok(operations)
}

fn to_json(value: &impl Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(Error::Serialize)
}

fn operations_of(envelope: &TransactionEnvelope) -> &[XdrOperation] {
    match envelope {
        TransactionEnvelope::TxV0(e) => &e.tx.operations,
        TransactionEnvelope::Tx(e) => &e.tx.operations,
        TransactionEnvelope::TxFeeBump(e) => {
            let FeeBumpTransactionInnerTx::Tx(inner) = &e.tx.inner_tx;
            &inner.tx.operations
        }
    }
}

fn operation_results(result: &TransactionResultResult) -> Option<&[OperationResult]> {
    match result {
        TransactionResultResult::TxSuccess(r) | TransactionResultResult::TxFailed(r) => Some(r),
        TransactionResultResult::TxFeeBumpInnerSuccess(inner)
        | TransactionResultResult::TxFeeBumpInnerFailed(inner) => match &inner.result.result {
            InnerTransactionResultResult::TxSuccess(r)
            | InnerTransactionResultResult::TxFailed(r) => Some(r),
            _ => None,
        },
        _ => None,
    }
}

fn accounts(envelope: &TransactionEnvelope) -> (String, String) {
    match envelope {
        TransactionEnvelope::TxV0(e) => {
            let source = base_address(&MuxedAccount::Ed25519(e.tx.source_account_ed25519.clone()));
            (source.clone(), source)
        }
        TransactionEnvelope::Tx(e) => {
            let source = base_address(&e.tx.source_account);
            (source.clone(), source)
        }
        TransactionEnvelope::TxFeeBump(e) => {
            let FeeBumpTransactionInnerTx::Tx(inner) = &e.tx.inner_tx;
            (
                base_address(&inner.tx.source_account),
                base_address(&e.tx.fee_source),
            )
        }
    }
}

fn base_address(account: &MuxedAccount) -> String {
    account.clone().account_id().to_string()
}

pub fn network_id(passphrase: &str) -> [u8; 32] {
    Sha256::digest(passphrase.as_bytes()).into()
}

pub fn match_envelopes(
    meta: &LedgerCloseMeta,
    network_id: [u8; 32],
) -> Result<Vec<&TransactionEnvelope>> {
    let mut by_hash = HashMap::new();
    for envelope in envelopes(meta) {
        by_hash.insert(envelope.hash(network_id)?, envelope);
    }
    results(meta)
        .into_iter()
        .map(|pair| &pair.transaction_hash)
        .map(|hash| {
            by_hash
                .get(&hash.0)
                .copied()
                .ok_or_else(|| Error::MissingEnvelope {
                    ledger: header(meta).header.ledger_seq,
                    hash: hash.to_string(),
                })
        })
        .collect()
}

fn envelopes(meta: &LedgerCloseMeta) -> Vec<&TransactionEnvelope> {
    let set = match meta {
        LedgerCloseMeta::V0(m) => return m.tx_set.txs.iter().collect(),
        LedgerCloseMeta::V1(m) => &m.tx_set,
        LedgerCloseMeta::V2(m) => &m.tx_set,
    };
    let GeneralizedTransactionSet::V1(set) = set;
    set.phases
        .iter()
        .flat_map(|phase| -> Vec<&TransactionEnvelope> {
            match phase {
                TransactionPhase::V0(components) => components
                    .iter()
                    .flat_map(|TxSetComponent::TxsetCompTxsMaybeDiscountedFee(c)| c.txs.iter())
                    .collect(),
                TransactionPhase::V1(parallel) => parallel
                    .execution_stages
                    .iter()
                    .flat_map(|stage| stage.0.iter())
                    .flat_map(|cluster| cluster.0.iter())
                    .collect(),
            }
        })
        .collect()
}

fn results(meta: &LedgerCloseMeta) -> Vec<&TransactionResultPair> {
    match meta {
        LedgerCloseMeta::V0(m) => m.tx_processing.iter().map(|t| &t.result).collect(),
        LedgerCloseMeta::V1(m) => m.tx_processing.iter().map(|t| &t.result).collect(),
        LedgerCloseMeta::V2(m) => m.tx_processing.iter().map(|t| &t.result).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stellar_xdr::{MuxedAccountMed25519, Uint256};

    #[test]
    fn muxed_account_becomes_base_address() {
        let key = Uint256([7; 32]);
        let muxed = MuxedAccount::MuxedEd25519(MuxedAccountMed25519 {
            id: 42,
            ed25519: key.clone(),
        });
        assert_eq!(
            base_address(&muxed),
            base_address(&MuxedAccount::Ed25519(key))
        );
        assert!(base_address(&muxed).starts_with('G'));
    }
}
