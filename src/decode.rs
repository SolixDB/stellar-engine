use stellar_xdr::{
    LedgerCloseMeta, LedgerCloseMetaBatch, LedgerHeaderHistoryEntry, Limits, ReadXdr,
};

use crate::error::{Error, Result};

const XDR_DEPTH_LIMIT: u32 = 500;

pub fn decode_batch(compressed: &[u8]) -> Result<LedgerCloseMetaBatch> {
    decode_xdr(&decompress(compressed)?)
}

pub fn decompress(compressed: &[u8]) -> Result<Vec<u8>> {
    zstd::stream::decode_all(compressed).map_err(Error::Decompress)
}

pub fn decode_xdr(xdr: &[u8]) -> Result<LedgerCloseMetaBatch> {
    Ok(LedgerCloseMetaBatch::from_xdr(
        xdr,
        Limits::depth(XDR_DEPTH_LIMIT),
    )?)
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

pub(crate) fn header(meta: &LedgerCloseMeta) -> &LedgerHeaderHistoryEntry {
    match meta {
        LedgerCloseMeta::V0(m) => &m.ledger_header,
        LedgerCloseMeta::V1(m) => &m.ledger_header,
        LedgerCloseMeta::V2(m) => &m.ledger_header,
    }
}
