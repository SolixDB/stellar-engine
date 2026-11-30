use stellar_xdr::LedgerCloseMeta;

use crate::decode::header;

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
