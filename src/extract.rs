use std::collections::HashMap;

use serde::Serialize;
use sha2::{Digest, Sha256};
use stellar_xdr::{
    ContractEvent, ContractEventBody, ContractEventType, FeeBumpTransactionInnerTx,
    GeneralizedTransactionSet, InnerTransactionResultResult, LedgerCloseMeta, Limits, MuxedAccount,
    Operation as XdrOperation, OperationBody, OperationResult, ScVal, TransactionEnvelope,
    TransactionMeta, TransactionPhase, TransactionResultPair, TransactionResultResult,
    TxSetComponent, WriteXdr,
};

use crate::decode::header;
use crate::error::{Error, Result};
use crate::scval::to_readable_json;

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
    pub return_value: Option<String>,
}

pub fn extract_operations(meta: &LedgerCloseMeta, network_id: [u8; 32]) -> Result<Vec<Operation>> {
    let envelopes = match_envelopes(meta, network_id)?;
    let mut operations = Vec::new();
    for (((pair, tx_meta), envelope), transaction_index) in results(meta)
        .into_iter()
        .zip(tx_metas(meta))
        .zip(envelopes)
        .zip(1..)
    {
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
                return_value: match op.body {
                    OperationBody::InvokeHostFunction(_) => {
                        return_value(tx_meta).map(to_json).transpose()?
                    }
                    _ => None,
                },
            });
        }
    }
    Ok(operations)
}

fn return_value(meta: &TransactionMeta) -> Option<&ScVal> {
    match meta {
        TransactionMeta::V3(m) => m.soroban_meta.as_ref().map(|s| &s.return_value),
        TransactionMeta::V4(m) => m.soroban_meta.as_ref()?.return_value.as_ref(),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub transaction_index: u32,
    pub index: u32,
    pub operation_index: Option<u32>,
    pub contract_id: Option<String>,
    pub kind: String,
    pub topics: Vec<String>,
    pub data: String,
    pub xdr: Vec<u8>,
}

pub fn extract_events(meta: &LedgerCloseMeta) -> Result<Vec<Event>> {
    let mut events = Vec::new();
    for (tx_meta, transaction_index) in tx_metas(meta).into_iter().zip(1..) {
        let kept = contract_events(tx_meta)
            .into_iter()
            .filter(|(event, _)| event.type_ != ContractEventType::Diagnostic);
        for ((event, operation_index), index) in kept.zip(1..) {
            let ContractEventBody::V0(body) = &event.body;
            events.push(Event {
                transaction_index,
                index,
                operation_index,
                contract_id: event.contract_id.as_ref().map(ToString::to_string),
                kind: event.type_.name().to_string(),
                topics: body
                    .topics
                    .iter()
                    .map(to_readable_json)
                    .collect::<Result<_>>()?,
                data: to_readable_json(&body.data)?,
                xdr: event.to_xdr(Limits::none())?,
            });
        }
    }
    Ok(events)
}

fn contract_events(meta: &TransactionMeta) -> Vec<(&ContractEvent, Option<u32>)> {
    match meta {
        TransactionMeta::V3(m) => m
            .soroban_meta
            .iter()
            .flat_map(|s| s.events.iter())
            .map(|e| (e, Some(1)))
            .collect(),
        TransactionMeta::V4(m) => m
            .operations
            .iter()
            .zip(1..)
            .flat_map(|(op, i)| op.events.iter().map(move |e| (e, Some(i))))
            .chain(m.events.iter().map(|e| (&e.event, None)))
            .collect(),
        _ => Vec::new(),
    }
}

fn to_json(value: &impl Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(Error::Serialize)
}

pub(crate) fn operations_of(envelope: &TransactionEnvelope) -> &[XdrOperation] {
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
    let (source, fee_source) = sources(envelope);
    let source = base_address(&source);
    let fee_account = fee_source.map_or_else(|| source.clone(), base_address);
    (source, fee_account)
}

/// Tx source and, for fee bumps only, the fee payer, muxed forms intact.
pub(crate) fn sources(envelope: &TransactionEnvelope) -> (MuxedAccount, Option<&MuxedAccount>) {
    match envelope {
        TransactionEnvelope::TxV0(e) => (
            MuxedAccount::Ed25519(e.tx.source_account_ed25519.clone()),
            None,
        ),
        TransactionEnvelope::Tx(e) => (e.tx.source_account.clone(), None),
        TransactionEnvelope::TxFeeBump(e) => {
            let FeeBumpTransactionInnerTx::Tx(inner) = &e.tx.inner_tx;
            (inner.tx.source_account.clone(), Some(&e.tx.fee_source))
        }
    }
}

pub(crate) fn base_address(account: &MuxedAccount) -> String {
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

fn tx_metas(meta: &LedgerCloseMeta) -> Vec<&TransactionMeta> {
    match meta {
        LedgerCloseMeta::V0(m) => m
            .tx_processing
            .iter()
            .map(|t| &t.tx_apply_processing)
            .collect(),
        LedgerCloseMeta::V1(m) => m
            .tx_processing
            .iter()
            .map(|t| &t.tx_apply_processing)
            .collect(),
        LedgerCloseMeta::V2(m) => m
            .tx_processing
            .iter()
            .map(|t| &t.tx_apply_processing)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stellar_xdr::{MuxedAccountMed25519, SorobanTransactionMeta, TransactionMetaV3, Uint256};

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

    #[test]
    fn reads_events_before_protocol_23() {
        let meta = TransactionMeta::V3(TransactionMetaV3 {
            soroban_meta: Some(SorobanTransactionMeta {
                events: vec![ContractEvent::default(); 2].try_into().unwrap(),
                ..Default::default()
            }),
            ..Default::default()
        });
        let events = contract_events(&meta);
        assert_eq!(events.len(), 2);
        assert!(events.iter().all(|(_, op)| *op == Some(1)));
    }
}
