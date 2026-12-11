use std::path::Path;
use std::time::Duration;

use futures_util::{StreamExt, stream};
use stellar_xdr::{LedgerCloseMeta, LedgerCloseMetaBatch};

use crate::checkpoint::{self, Saver};
use crate::datalake::DataLake;
use crate::decode::ledger_sequence;
use crate::error::Error;
use crate::layout::batch_range;

const POLL_INTERVAL: Duration = Duration::from_secs(5);

pub async fn follow<E: From<Error>>(
    lake: &DataLake,
    start: u32,
    concurrency: usize,
    checkpoint: &Path,
    mut handler: impl AsyncFnMut(LedgerCloseMeta) -> Result<(), E>,
) -> Result<(), E> {
    let next = match checkpoint::load(checkpoint)? {
        Some(done) => done + 1,
        None => start,
    };

    let mut saver = Saver::new(checkpoint);
    let result = follow_from(lake, next, concurrency, async |meta, _| -> Result<(), E> {
        let seq = ledger_sequence(&meta);
        handler(meta).await?;
        Ok(saver.done(seq)?)
    })
    .await;
    let flushed = saver.flush();
    result?;
    Ok(flushed?)
}

pub(crate) async fn follow_from<E: From<Error>>(
    lake: &DataLake,
    mut next: u32,
    concurrency: usize,
    mut handler: impl AsyncFnMut(LedgerCloseMeta, bool) -> Result<(), E>,
) -> Result<(), E> {
    let first_batch = batch_range(lake.config(), next).0;
    let step = lake.config().ledgers_per_batch as usize;
    let mut batches = stream::iter((first_batch..).step_by(step))
        .map(|ledger| lake.fetch_batch(ledger))
        .buffered(concurrency.max(1));
    while let Some(result) = batches.next().await {
        let batch = match result {
            Ok(batch) => batch,
            Err(Error::NotFound { .. }) => break,
            Err(e) => return Err(e.into()),
        };
        next = handle(batch, next, false, &mut handler).await?;
    }
    drop(batches);

    loop {
        let batch = match lake.fetch_batch(next).await {
            Ok(batch) => batch,
            Err(Error::NotFound { .. }) => {
                tokio::time::sleep(POLL_INTERVAL).await;
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        next = handle(batch, next, true, &mut handler).await?;
    }
}

async fn handle<E: From<Error>>(
    batch: LedgerCloseMetaBatch,
    next: u32,
    at_tip: bool,
    handler: &mut impl AsyncFnMut(LedgerCloseMeta, bool) -> Result<(), E>,
) -> Result<u32, E> {
    for meta in batch.ledger_close_metas.into_vec() {
        if ledger_sequence(&meta) < next {
            continue;
        }
        handler(meta, at_tip).await?;
    }
    Ok(batch.end_sequence + 1)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::datalake::PUBNET_PASSPHRASE;
    use crate::datalake::tests::{CONFIG, Reply, serve};

    const FIXTURE: &[u8] = include_bytes!("../fixtures/FC18F2E8--65473815.xdr.zst");

    #[tokio::test]
    async fn switches_to_tip_on_not_found_then_waits() {
        let path =
            std::env::temp_dir().join(format!("stellar-engine-{}-follow-wait", std::process::id()));
        checkpoint::save(&path, 65473814).unwrap();

        let (url, server) = serve(vec![
            Reply::Body(CONFIG.as_bytes()),
            Reply::Status(404),
            Reply::Status(404),
            Reply::Body(FIXTURE),
        ]);
        let lake = DataLake::connect(url, PUBNET_PASSPHRASE).await.unwrap();

        let began = Instant::now();
        let mut seen = Vec::new();
        let result = follow(&lake, 1, 1, &path, async |meta| {
            seen.push(ledger_sequence(&meta));
            Err::<(), _>(anyhow::anyhow!("stop"))
        })
        .await;

        assert_eq!(result.unwrap_err().to_string(), "stop");
        assert_eq!(seen, [65473815]);
        assert!(began.elapsed() >= POLL_INTERVAL);
        assert_eq!(server.join().unwrap(), 4);
        assert_eq!(checkpoint::load(&path).unwrap(), Some(65473814));
        std::fs::remove_file(&path).unwrap();
    }
}
