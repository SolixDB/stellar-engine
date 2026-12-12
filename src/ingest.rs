use std::ops::RangeInclusive;

use stellar_xdr::LedgerCloseMeta;

use crate::datalake::DataLake;
use crate::decode::ledger_sequence;
use crate::error::Result;
use crate::extract::network_id;
use crate::follow::follow_from;
use crate::plugin::Plugin;
use crate::replay::replay_from;
use crate::rows::Rows;

pub const BATCH_LEDGERS: usize = 100;

pub async fn ingest_range(
    lake: &DataLake,
    plugins: &mut [&mut dyn Plugin],
    range: RangeInclusive<u32>,
    concurrency: usize,
    batch_ledgers: usize,
) -> Result<()> {
    let (start, end) = (*range.start(), *range.end());
    let mut batch = Batch::start(plugins, lake, batch_ledgers, start).await?;
    let Some(first) = batch.first().filter(|&first| first <= end) else {
        return Ok(());
    };
    replay_from(lake, first, end, concurrency, async |meta| {
        batch.push(&meta, false).await
    })
    .await?;
    batch.flush().await
}

pub async fn ingest_follow(
    lake: &DataLake,
    plugins: &mut [&mut dyn Plugin],
    start: u32,
    concurrency: usize,
    batch_ledgers: usize,
) -> Result<()> {
    let mut batch = Batch::start(plugins, lake, batch_ledgers, start).await?;
    let Some(first) = batch.first() else {
        return Ok(());
    };
    follow_from(lake, first, concurrency, async |meta, at_tip| {
        batch.push(&meta, at_tip).await
    })
    .await
}

struct Batch<'a, 'p> {
    plugins: &'a mut [&'p mut dyn Plugin],
    next: Vec<u32>,
    pending: Vec<bool>,
    network_id: [u8; 32],
    size: usize,
    ledgers: usize,
    last: u32,
}

impl<'a, 'p> Batch<'a, 'p> {
    async fn start(
        plugins: &'a mut [&'p mut dyn Plugin],
        lake: &DataLake,
        size: usize,
        start: u32,
    ) -> Result<Self> {
        let mut next = Vec::with_capacity(plugins.len());
        for plugin in plugins.iter_mut() {
            next.push(match plugin.start().await? {
                Some(done) => done.saturating_add(1),
                None => start,
            });
        }
        Ok(Self {
            pending: vec![false; plugins.len()],
            plugins,
            next,
            network_id: network_id(&lake.config().network_passphrase),
            size: size.max(1),
            ledgers: 0,
            last: 0,
        })
    }

    fn first(&self) -> Option<u32> {
        self.next.iter().copied().min()
    }

    async fn push(&mut self, meta: &LedgerCloseMeta, at_tip: bool) -> Result<()> {
        let seq = ledger_sequence(meta);
        let mut rows = Rows::default();
        rows.add(meta, self.network_id)?;
        for (i, plugin) in self.plugins.iter_mut().enumerate() {
            if seq >= self.next[i] {
                plugin.on_ledger(meta, &rows)?;
                self.pending[i] = true;
            }
        }
        self.ledgers += 1;
        self.last = seq;
        if at_tip || self.ledgers >= self.size {
            self.flush().await?;
        }
        Ok(())
    }

    async fn flush(&mut self) -> Result<()> {
        for (i, plugin) in self.plugins.iter_mut().enumerate() {
            if self.pending[i] {
                plugin.commit(self.last).await?;
                self.pending[i] = false;
            }
        }
        self.ledgers = 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datalake::PUBNET_PASSPHRASE;
    use crate::datalake::tests::{CONFIG, Reply, serve};
    use crate::decode::decode_batch;
    use crate::plugin::tests::MemoryPlugin;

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
        plugins: &mut [&mut dyn Plugin],
        lake: &DataLake,
        ledgers: RangeInclusive<u32>,
        at_tip: bool,
    ) -> Result<()> {
        let mut batch = Batch::start(plugins, lake, 100, *ledgers.start()).await?;
        for seq in ledgers {
            batch.push(&ledger(seq), at_tip).await?;
        }
        batch.flush().await
    }

    fn stored_ledgers(plugin: &MemoryPlugin) -> Vec<u32> {
        plugin
            .stored
            .ledgers
            .iter()
            .map(|r| r.ledger_sequence)
            .collect()
    }

    #[tokio::test]
    async fn writes_full_batches_then_the_rest() {
        let lake = lake().await;
        let mut plugin = MemoryPlugin::default();
        push_all(&mut [&mut plugin], &lake, 1..=250, false)
            .await
            .unwrap();
        assert_eq!(plugin.commits, [(100, 100), (100, 200), (50, 250)]);
        assert_eq!(plugin.checkpoint, Some(250));
    }

    #[tokio::test]
    async fn writes_every_ledger_at_the_tip() {
        let lake = lake().await;
        let mut plugin = MemoryPlugin::default();
        push_all(&mut [&mut plugin], &lake, 1..=3, true)
            .await
            .unwrap();
        assert_eq!(plugin.commits, [(1, 1), (1, 2), (1, 3)]);
    }

    #[tokio::test]
    async fn crash_before_checkpoint_is_rolled_back_on_start() {
        let lake = lake().await;
        let mut plugin = MemoryPlugin {
            crash_on_commit: Some(2),
            ..Default::default()
        };
        assert!(
            push_all(&mut [&mut plugin], &lake, 1..=250, false)
                .await
                .is_err()
        );
        assert_eq!(plugin.checkpoint, Some(100));
        assert_eq!(stored_ledgers(&plugin).len(), 200);

        plugin.crash_on_commit = None;
        assert_eq!(plugin.start().await.unwrap(), Some(100));
        assert_eq!(stored_ledgers(&plugin), (1..=100).collect::<Vec<_>>());

        push_all(&mut [&mut plugin], &lake, 101..=250, false)
            .await
            .unwrap();
        assert_eq!(stored_ledgers(&plugin), (1..=250).collect::<Vec<_>>());
        assert_eq!(plugin.stored.transactions.len(), 250 * 154);
        assert_eq!(plugin.checkpoint, Some(250));
    }

    #[tokio::test]
    async fn crash_on_first_write_leaves_nothing() {
        let lake = lake().await;
        let mut plugin = MemoryPlugin {
            crash_on_commit: Some(1),
            ..Default::default()
        };
        assert!(
            push_all(&mut [&mut plugin], &lake, 1..=10, false)
                .await
                .is_err()
        );
        assert_eq!(plugin.start().await.unwrap(), None);
        assert!(plugin.stored.is_empty());
    }

    #[tokio::test]
    async fn range_resumes_after_checkpoint_and_cleans_up() {
        let (url, server) = serve(vec![Reply::Body(CONFIG.as_bytes()), Reply::Body(FIXTURE)]);
        let lake = DataLake::connect(url, PUBNET_PASSPHRASE).await.unwrap();
        let mut plugin = MemoryPlugin {
            checkpoint: Some(65473814),
            ..Default::default()
        };
        push_all(&mut [&mut plugin], &lake, 65473815..=65473815, false)
            .await
            .unwrap();
        plugin.checkpoint = Some(65473814);

        ingest_range(&lake, &mut [&mut plugin], 1..=65473815, 1, 100)
            .await
            .unwrap();
        assert_eq!(stored_ledgers(&plugin), [65473815]);
        assert_eq!(plugin.stored.transactions.len(), 154);
        assert_eq!(plugin.checkpoint, Some(65473815));
        assert_eq!(server.join().unwrap(), 2);
    }

    #[tokio::test]
    async fn range_already_done_does_nothing() {
        let lake = lake().await;
        let mut plugin = MemoryPlugin {
            checkpoint: Some(500),
            ..Default::default()
        };
        ingest_range(&lake, &mut [&mut plugin], 1..=500, 1, 100)
            .await
            .unwrap();
        assert!(plugin.commits.is_empty());
    }

    #[tokio::test]
    async fn plugin_ahead_skips_what_it_has() {
        let lake = lake().await;
        let mut ahead = MemoryPlugin {
            checkpoint: Some(100),
            ..Default::default()
        };
        let mut new = MemoryPlugin::default();
        push_all(&mut [&mut ahead, &mut new], &lake, 1..=250, false)
            .await
            .unwrap();
        assert_eq!(ahead.commits, [(100, 200), (50, 250)]);
        assert_eq!(stored_ledgers(&ahead), (101..=250).collect::<Vec<_>>());
        assert_eq!(new.commits, [(100, 100), (100, 200), (50, 250)]);
        assert_eq!(stored_ledgers(&new), (1..=250).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn one_plugin_crashing_keeps_the_other_committed() {
        let lake = lake().await;
        let mut ok = MemoryPlugin::default();
        let mut crashing = MemoryPlugin {
            crash_on_commit: Some(2),
            ..Default::default()
        };
        assert!(
            push_all(&mut [&mut ok, &mut crashing], &lake, 1..=250, false)
                .await
                .is_err()
        );
        assert_eq!(ok.checkpoint, Some(200));
        assert_eq!(crashing.checkpoint, Some(100));

        crashing.crash_on_commit = None;
        push_all(&mut [&mut ok, &mut crashing], &lake, 1..=250, false)
            .await
            .unwrap();
        for plugin in [&ok, &crashing] {
            assert_eq!(stored_ledgers(plugin), (1..=250).collect::<Vec<_>>());
            assert_eq!(plugin.checkpoint, Some(250));
        }
        assert_eq!(ok.commits, [(100, 100), (100, 200), (50, 250)]);
        assert_eq!(
            crashing.commits,
            [(100, 100), (100, 200), (100, 200), (50, 250)]
        );
    }

    #[tokio::test]
    async fn range_runs_only_the_plugin_behind() {
        let (url, server) = serve(vec![Reply::Body(CONFIG.as_bytes()), Reply::Body(FIXTURE)]);
        let lake = DataLake::connect(url, PUBNET_PASSPHRASE).await.unwrap();
        let mut done = MemoryPlugin {
            checkpoint: Some(65473815),
            ..Default::default()
        };
        let mut behind = MemoryPlugin::default();
        ingest_range(
            &lake,
            &mut [&mut done, &mut behind],
            65473815..=65473815,
            1,
            100,
        )
        .await
        .unwrap();
        assert!(done.commits.is_empty());
        assert_eq!(stored_ledgers(&behind), [65473815]);
        assert_eq!(behind.checkpoint, Some(65473815));
        assert_eq!(server.join().unwrap(), 2);
    }

    #[tokio::test]
    async fn no_plugins_does_nothing() {
        let lake = lake().await;
        ingest_range(&lake, &mut [], 1..=500, 1, 100).await.unwrap();
        ingest_follow(&lake, &mut [], 1, 1, 100).await.unwrap();
    }
}
