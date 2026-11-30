use std::collections::HashMap;

use sha2::{Digest, Sha256};
use stellar_xdr::{
    GeneralizedTransactionSet, Hash, LedgerCloseMeta, TransactionEnvelope, TransactionPhase,
    TxSetComponent,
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
    result_hashes(meta)
        .into_iter()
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

fn result_hashes(meta: &LedgerCloseMeta) -> Vec<&Hash> {
    match meta {
        LedgerCloseMeta::V0(m) => m
            .tx_processing
            .iter()
            .map(|t| &t.result.transaction_hash)
            .collect(),
        LedgerCloseMeta::V1(m) => m
            .tx_processing
            .iter()
            .map(|t| &t.result.transaction_hash)
            .collect(),
        LedgerCloseMeta::V2(m) => m
            .tx_processing
            .iter()
            .map(|t| &t.result.transaction_hash)
            .collect(),
    }
}
