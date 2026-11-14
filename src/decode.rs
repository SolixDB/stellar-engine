use stellar_xdr::{
    LedgerCloseMeta, LedgerCloseMetaBatch, LedgerHeaderHistoryEntry, Limits, ReadXdr,
};

use crate::error::{Error, Result};

pub fn decode_batch(compressed: &[u8]) -> Result<LedgerCloseMetaBatch> {
    let xdr = zstd::stream::decode_all(compressed).map_err(Error::Decompress)?;
    Ok(LedgerCloseMetaBatch::from_xdr(xdr, Limits::none())?)
}

pub fn ledger_sequence(meta: &LedgerCloseMeta) -> u32 {
    header(meta).header.ledger_seq
}

pub fn transaction_count(meta: &LedgerCloseMeta) -> usize {
    match meta {
        LedgerCloseMeta::V0(m) => m.tx_processing.len(),
        LedgerCloseMeta::V1(m) => m.tx_processing.len(),
        LedgerCloseMeta::V2(m) => m.tx_processing.len(),
    }
}

fn header(meta: &LedgerCloseMeta) -> &LedgerHeaderHistoryEntry {
    match meta {
        LedgerCloseMeta::V0(m) => &m.ledger_header,
        LedgerCloseMeta::V1(m) => &m.ledger_header,
        LedgerCloseMeta::V2(m) => &m.ledger_header,
    }
}
