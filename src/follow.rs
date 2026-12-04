use std::path::Path;
use std::time::Duration;

use stellar_xdr::LedgerCloseMeta;

use crate::checkpoint;
use crate::datalake::DataLake;
use crate::decode::ledger_sequence;
use crate::error::Error;

const POLL_INTERVAL: Duration = Duration::from_secs(5);

pub async fn follow<E: From<Error>>(
    lake: &DataLake,
    start: u32,
    checkpoint: &Path,
    mut handler: impl AsyncFnMut(LedgerCloseMeta) -> Result<(), E>,
) -> Result<(), E> {
    let mut next = match checkpoint::load(checkpoint)? {
        Some(done) => done + 1,
        None => start,
    };
    loop {
        let batch = match lake.fetch_batch(next).await {
            Ok(batch) => batch,
            Err(Error::NotFound { .. }) => {
                tokio::time::sleep(POLL_INTERVAL).await;
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        for meta in batch.ledger_close_metas.into_vec() {
            let seq = ledger_sequence(&meta);
            if seq < next {
                continue;
            }
            handler(meta).await?;
            checkpoint::save(checkpoint, seq)?;
        }
        next = batch.end_sequence + 1;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::datalake::PUBNET_PASSPHRASE;
    use crate::datalake::tests::{CONFIG, Reply, serve};

    const FIXTURE: &[u8] = include_bytes!("../fixtures/FC18F2E8--65473815.xdr.zst");

    #[tokio::test]
    async fn waits_on_not_found_then_handles_ledger() {
        let path =
            std::env::temp_dir().join(format!("stellar-engine-{}-follow-wait", std::process::id()));
        checkpoint::save(&path, 65473814).unwrap();

        let (url, server) = serve(vec![
            Reply::Body(CONFIG.as_bytes()),
            Reply::Status(404),
            Reply::Body(FIXTURE),
        ]);
        let lake = DataLake::connect(url, PUBNET_PASSPHRASE).await.unwrap();

        let began = Instant::now();
        let mut seen = Vec::new();
        let result = follow(&lake, 1, &path, async |meta| {
            seen.push(ledger_sequence(&meta));
            Err::<(), _>(anyhow::anyhow!("stop"))
        })
        .await;

        assert_eq!(result.unwrap_err().to_string(), "stop");
        assert_eq!(seen, [65473815]);
        assert!(began.elapsed() >= POLL_INTERVAL);
        assert_eq!(server.join().unwrap(), 3);
        assert_eq!(checkpoint::load(&path).unwrap(), Some(65473814));
        std::fs::remove_file(&path).unwrap();
    }
}
