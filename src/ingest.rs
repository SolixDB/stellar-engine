use std::ops::RangeInclusive;

use stellar_xdr::LedgerCloseMeta;

use crate::datalake::DataLake;
use crate::decode::ledger_sequence;
use crate::error::Result;
use crate::extract::network_id;
use crate::follow::follow_from;
use crate::replay::replay_from;
use crate::rows::Rows;
use crate::sink::Sink;

pub const BATCH_LEDGERS: usize = 100;

pub async fn ingest_range(
    lake: &DataLake,
    sink: &mut impl Sink,
    range: RangeInclusive<u32>,
    concurrency: usize,
    batch_ledgers: usize,
) -> Result<()> {
    let (start, end) = (*range.start(), *range.end());
    let first = match sink.start().await? {
        Some(done) if done >= end => return Ok(()),
        Some(done) => done + 1,
        None => start,
    };
    if first > end {
        return Ok(());
    }
    let mut batch = Batch::new(sink, lake, batch_ledgers);
    replay_from(lake, first, end, concurrency, async |meta| {
        batch.push(&meta, false).await
    })
    .await?;
    batch.flush().await
}

pub async fn ingest_follow(
    lake: &DataLake,
    sink: &mut impl Sink,
    start: u32,
    concurrency: usize,
    batch_ledgers: usize,
) -> Result<()> {
    let first = match sink.start().await? {
        Some(done) => done + 1,
        None => start,
    };
    let mut batch = Batch::new(sink, lake, batch_ledgers);
    follow_from(lake, first, concurrency, async |meta, at_tip| {
        batch.push(&meta, at_tip).await
    })
    .await
}

struct Batch<'a, S> {
    sink: &'a mut S,
    network_id: [u8; 32],
    size: usize,
    rows: Rows,
    last: u32,
}

impl<'a, S: Sink> Batch<'a, S> {
    fn new(sink: &'a mut S, lake: &DataLake, size: usize) -> Self {
        Self {
            sink,
            network_id: network_id(&lake.config().network_passphrase),
            size: size.max(1),
            rows: Rows::default(),
            last: 0,
        }
    }

    async fn push(&mut self, meta: &LedgerCloseMeta, at_tip: bool) -> Result<()> {
        self.rows.add(meta, self.network_id)?;
        self.last = ledger_sequence(meta);
        if at_tip || self.rows.ledger_count() >= self.size {
            self.flush().await?;
        }
        Ok(())
    }

    async fn flush(&mut self) -> Result<()> {
        if !self.rows.is_empty() {
            self.sink.write(&self.rows, self.last).await?;
            self.rows = Rows::default();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datalake::PUBNET_PASSPHRASE;
    use crate::datalake::tests::{CONFIG, Reply, serve};
    use crate::decode::decode_batch;
    use crate::sink::tests::MemorySink;

    const FIXTURE: &[u8] = include_bytes!("../fixtures/FC18F2E8--65473815.xdr.zst");

    fn ledger(seq: u32) -> LedgerCloseMeta {
        let mut meta = decode_batch(FIXTURE).unwrap().ledger_close_metas[0].clone();
        match &mut meta {
            LedgerCloseMeta::V0(m) => m.ledger_header.header.ledger_seq = seq,
            LedgerCloseMeta::V1(m) => m.ledger_header.header.ledger_seq = seq,
            LedgerCloseMeta::V2(m) => m.ledger_header.header.ledger_seq = seq,
        }
        meta
    }

    async fn lake() -> DataLake {
        let (url, _server) = serve(vec![Reply::Body(CONFIG.as_bytes())]);
        DataLake::connect(url, PUBNET_PASSPHRASE).await.unwrap()
    }

    async fn push_all(
        sink: &mut MemorySink,
        lake: &DataLake,
        ledgers: RangeInclusive<u32>,
        at_tip: bool,
    ) -> Result<()> {
        let mut batch = Batch::new(sink, lake, 100);
        for seq in ledgers {
            batch.push(&ledger(seq), at_tip).await?;
        }
        batch.flush().await
    }

    fn stored_ledgers(sink: &MemorySink) -> Vec<u32> {
        sink.stored
            .ledgers
            .iter()
            .map(|r| r.ledger_sequence)
            .collect()
    }

    #[tokio::test]
    async fn writes_full_batches_then_the_rest() {
        let lake = lake().await;
        let mut sink = MemorySink::default();
        push_all(&mut sink, &lake, 1..=250, false).await.unwrap();
        assert_eq!(sink.writes, [(100, 100), (100, 200), (50, 250)]);
        assert_eq!(sink.checkpoint, Some(250));
    }

    #[tokio::test]
    async fn writes_every_ledger_at_the_tip() {
        let lake = lake().await;
        let mut sink = MemorySink::default();
        push_all(&mut sink, &lake, 1..=3, true).await.unwrap();
        assert_eq!(sink.writes, [(1, 1), (1, 2), (1, 3)]);
    }

    #[tokio::test]
    async fn crash_before_checkpoint_is_rolled_back_on_start() {
        let lake = lake().await;
        let mut sink = MemorySink {
            crash_on_write: Some(2),
            ..Default::default()
        };
        assert!(push_all(&mut sink, &lake, 1..=250, false).await.is_err());
        assert_eq!(sink.checkpoint, Some(100));
        assert_eq!(stored_ledgers(&sink).len(), 200);

        sink.crash_on_write = None;
        assert_eq!(sink.start().await.unwrap(), Some(100));
        assert_eq!(stored_ledgers(&sink), (1..=100).collect::<Vec<_>>());

        push_all(&mut sink, &lake, 101..=250, false).await.unwrap();
        assert_eq!(stored_ledgers(&sink), (1..=250).collect::<Vec<_>>());
        assert_eq!(sink.stored.transactions.len(), 250 * 154);
        assert_eq!(sink.checkpoint, Some(250));
    }

    #[tokio::test]
    async fn crash_on_first_write_leaves_nothing() {
        let lake = lake().await;
        let mut sink = MemorySink {
            crash_on_write: Some(1),
            ..Default::default()
        };
        assert!(push_all(&mut sink, &lake, 1..=10, false).await.is_err());
        assert_eq!(sink.start().await.unwrap(), None);
        assert!(sink.stored.is_empty());
    }

    #[tokio::test]
    async fn range_resumes_after_checkpoint_and_cleans_up() {
        let (url, server) = serve(vec![Reply::Body(CONFIG.as_bytes()), Reply::Body(FIXTURE)]);
        let lake = DataLake::connect(url, PUBNET_PASSPHRASE).await.unwrap();
        let mut sink = MemorySink {
            checkpoint: Some(65473814),
            ..Default::default()
        };
        push_all(&mut sink, &lake, 65473815..=65473815, false)
            .await
            .unwrap();
        sink.checkpoint = Some(65473814);

        ingest_range(&lake, &mut sink, 1..=65473815, 1, 100)
            .await
            .unwrap();
        assert_eq!(stored_ledgers(&sink), [65473815]);
        assert_eq!(sink.stored.transactions.len(), 154);
        assert_eq!(sink.checkpoint, Some(65473815));
        assert_eq!(server.join().unwrap(), 2);
    }

    #[tokio::test]
    async fn range_already_done_does_nothing() {
        let lake = lake().await;
        let mut sink = MemorySink {
            checkpoint: Some(500),
            ..Default::default()
        };
        ingest_range(&lake, &mut sink, 1..=500, 1, 100)
            .await
            .unwrap();
        assert!(sink.writes.is_empty());
    }
}
