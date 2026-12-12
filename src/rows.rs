use clickhouse::Row;
use serde::{Deserialize, Serialize};
use stellar_xdr::LedgerCloseMeta;

use crate::error::Result;
use crate::extract::{extract_events, extract_ledger, extract_operations, extract_transactions};

#[derive(Debug, Clone, PartialEq, Eq, Row, Serialize, Deserialize)]
pub struct LedgerRow {
    pub ledger_sequence: u32,
    pub close_time: u32,
    pub hash: String,
    pub protocol_version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Row, Serialize, Deserialize)]
pub struct TransactionRow {
    pub ledger_sequence: u32,
    pub close_time: u32,
    pub transaction_index: u32,
    pub hash: String,
    pub source_account: String,
    pub fee_account: String,
    pub fee_charged: i64,
    pub successful: bool,
    pub result_code: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Row, Serialize, Deserialize)]
pub struct OperationRow {
    pub ledger_sequence: u32,
    pub close_time: u32,
    pub transaction_index: u32,
    pub operation_index: u32,
    pub source_account: String,
    pub kind: String,
    pub body: String,
    pub result: Option<String>,
    pub return_value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Row, Serialize, Deserialize)]
pub struct EventRow {
    pub ledger_sequence: u32,
    pub close_time: u32,
    pub transaction_index: u32,
    pub event_index: u32,
    pub operation_index: Option<u32>,
    pub contract_id: String,
    pub kind: String,
    pub topics: Vec<String>,
    pub data: String,
    #[serde(with = "serde_bytes")]
    pub xdr: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rows {
    pub ledgers: Vec<LedgerRow>,
    pub transactions: Vec<TransactionRow>,
    pub operations: Vec<OperationRow>,
    pub events: Vec<EventRow>,
}

impl Rows {
    pub fn add(&mut self, meta: &LedgerCloseMeta, network_id: [u8; 32]) -> Result<()> {
        let ledger = extract_ledger(meta);
        let (ledger_sequence, close_time) = (ledger.sequence, close_time(ledger.close_time));
        let transactions = extract_transactions(meta, network_id)?;
        let operations = extract_operations(meta, network_id)?;
        let events = extract_events(meta)?;

        self.ledgers.push(LedgerRow {
            ledger_sequence,
            close_time,
            hash: ledger.hash,
            protocol_version: ledger.protocol_version,
        });
        self.transactions
            .extend(transactions.into_iter().map(|t| TransactionRow {
                ledger_sequence,
                close_time,
                transaction_index: t.index,
                hash: t.hash,
                source_account: t.source_account,
                fee_account: t.fee_account,
                fee_charged: t.fee_charged,
                successful: t.successful,
                result_code: t.result_code,
            }));
        self.operations
            .extend(operations.into_iter().map(|o| OperationRow {
                ledger_sequence,
                close_time,
                transaction_index: o.transaction_index,
                operation_index: o.index,
                source_account: o.source_account,
                kind: o.kind,
                body: o.body,
                result: o.result,
                return_value: o.return_value,
            }));
        self.events.extend(events.into_iter().map(|e| EventRow {
            ledger_sequence,
            close_time,
            transaction_index: e.transaction_index,
            event_index: e.index,
            operation_index: e.operation_index,
            contract_id: e.contract_id.unwrap_or_default(),
            kind: e.kind,
            topics: e.topics,
            data: e.data,
            xdr: e.xdr,
        }));
        Ok(())
    }

    pub fn extend(&mut self, other: &Rows) {
        self.ledgers.extend_from_slice(&other.ledgers);
        self.transactions.extend_from_slice(&other.transactions);
        self.operations.extend_from_slice(&other.operations);
        self.events.extend_from_slice(&other.events);
    }

    pub fn ledger_count(&self) -> usize {
        self.ledgers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ledgers.is_empty()
    }
}

fn close_time(seconds: u64) -> u32 {
    // DateTime is u32 seconds, enough until 2106.
    u32::try_from(seconds).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datalake::PUBNET_PASSPHRASE;
    use crate::decode::decode_batch;
    use crate::extract::network_id;

    const FIXTURE: &[u8] = include_bytes!("../fixtures/FC18F2E8--65473815.xdr.zst");
    const EARLY_FIXTURE: &[u8] = include_bytes!("../fixtures/FCF8DA7F--50800000.xdr.zst");

    fn rows(fixture: &[u8]) -> Rows {
        let batch = decode_batch(fixture).unwrap();
        let mut rows = Rows::default();
        rows.add(&batch.ledger_close_metas[0], network_id(PUBNET_PASSPHRASE))
            .unwrap();
        rows
    }

    #[test]
    fn one_ledger_to_rows() {
        let rows = rows(FIXTURE);
        assert_eq!(rows.ledger_count(), 1);
        assert_eq!(rows.ledgers[0].ledger_sequence, 65473815);
        assert_eq!(rows.transactions.len(), 154);
        assert_eq!(rows.operations.len(), 417);
        assert_eq!(rows.events.len(), 310);
    }

    #[test]
    fn extend_appends_every_table() {
        let one = rows(FIXTURE);
        let mut both = rows(EARLY_FIXTURE);
        let early = both.clone();
        both.extend(&one);
        assert_eq!(both.ledger_count(), 2);
        assert_eq!(
            both.transactions.len(),
            early.transactions.len() + one.transactions.len()
        );
        assert_eq!(
            both.operations.len(),
            early.operations.len() + one.operations.len()
        );
        assert_eq!(both.events.len(), early.events.len() + one.events.len());
        assert_eq!(both.ledgers[1], one.ledgers[0]);
    }

    #[test]
    fn every_row_carries_its_ledger() {
        let rows = rows(FIXTURE);
        let ledger = &rows.ledgers[0];
        let stamps = rows
            .transactions
            .iter()
            .map(|t| (t.ledger_sequence, t.close_time))
            .chain(
                rows.operations
                    .iter()
                    .map(|o| (o.ledger_sequence, o.close_time)),
            )
            .chain(
                rows.events
                    .iter()
                    .map(|e| (e.ledger_sequence, e.close_time)),
            );
        for stamp in stamps {
            assert_eq!(stamp, (ledger.ledger_sequence, ledger.close_time));
        }
    }

    #[test]
    fn keys_are_unique() {
        for fixture in [FIXTURE, EARLY_FIXTURE] {
            let rows = rows(fixture);
            let mut txs: Vec<_> = rows
                .transactions
                .iter()
                .map(|t| t.transaction_index)
                .collect();
            let mut ops: Vec<_> = rows
                .operations
                .iter()
                .map(|o| (o.transaction_index, o.operation_index))
                .collect();
            let mut events: Vec<_> = rows
                .events
                .iter()
                .map(|e| (e.transaction_index, e.event_index))
                .collect();
            let lens = (txs.len(), ops.len(), events.len());
            txs.dedup();
            ops.sort();
            ops.dedup();
            events.sort();
            events.dedup();
            assert_eq!((txs.len(), ops.len(), events.len()), lens);
        }
    }

    #[test]
    fn rows_append() {
        let batch = decode_batch(FIXTURE).unwrap();
        let mut rows = Rows::default();
        for _ in 0..2 {
            rows.add(&batch.ledger_close_metas[0], network_id(PUBNET_PASSPHRASE))
                .unwrap();
        }
        assert_eq!(rows.ledger_count(), 2);
        assert_eq!(rows.transactions.len(), 308);
    }
}
