use std::ops::RangeInclusive;
use std::path::Path;

use futures_util::{StreamExt, TryStreamExt, stream};
use stellar_xdr::LedgerCloseMeta;

use crate::checkpoint::{self, Saver};
use crate::datalake::DataLake;
use crate::decode::ledger_sequence;
use crate::error::Error;
use crate::layout::batch_range;

pub async fn replay<E: From<Error>>(
    lake: &DataLake,
    range: RangeInclusive<u32>,
    concurrency: usize,
    checkpoint: &Path,
    mut handler: impl AsyncFnMut(LedgerCloseMeta) -> Result<(), E>,
) -> Result<(), E> {
    let (start, end) = (*range.start(), *range.end());
    let start = match checkpoint::load(checkpoint)? {
        Some(done) if done >= end => return Ok(()),
        Some(done) => start.max(done + 1),
        None => start,
    };
    if start > end {
        return Ok(());
    }

    let first_batch = batch_range(lake.config(), start).0;
    let step = lake.config().ledgers_per_batch as usize;
    let mut batches = stream::iter((first_batch..=end).step_by(step))
        .map(|ledger| lake.fetch_batch(ledger))
        .buffered(concurrency.max(1));

    let mut saver = Saver::new(checkpoint);
    let result = async {
        while let Some(batch) = batches.try_next().await? {
            for meta in batch.ledger_close_metas.into_vec() {
                let seq = ledger_sequence(&meta);
                if seq < start || seq > end {
                    continue;
                }
                handler(meta).await?;
                saver.done(seq)?;
            }
        }
        Ok::<_, E>(())
    }
    .await;
    let flushed = saver.flush();
    result?;
    Ok(flushed?)
}
