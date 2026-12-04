use std::path::{Path, PathBuf};
use std::time::Duration;

use stellar_engine::{
    DataLake, Error, PUBNET_PASSPHRASE, PUBNET_URL, checkpoint, follow, ledger_sequence,
};

const KNOWN_LEDGER: u32 = 65473815;
const TIMEOUT: Duration = Duration::from_secs(120);

fn temp_checkpoint(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("stellar-engine-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

async fn connect() -> DataLake {
    DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE)
        .await
        .unwrap()
}

async fn exists(lake: &DataLake, ledger: u32) -> bool {
    match lake.fetch_batch(ledger).await {
        Ok(_) => true,
        Err(Error::NotFound { .. }) => false,
        Err(e) => panic!("{e}"),
    }
}

async fn find_tip(lake: &DataLake) -> u32 {
    let mut lo = KNOWN_LEDGER;
    let mut step = 1024;
    while exists(lake, lo + step).await {
        lo += step;
        step *= 2;
    }
    let mut hi = lo + step;
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if exists(lake, mid).await {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

async fn follow_until(path: &Path, start: u32, last: u32) -> Vec<u32> {
    let lake = connect().await;
    let mut seen = Vec::new();
    let run = follow(&lake, start, 4, path, async |meta| {
        let seq = ledger_sequence(&meta);
        seen.push(seq);
        anyhow::ensure!(seq < last, "stop");
        Ok(())
    });
    let result = tokio::time::timeout(TIMEOUT, run)
        .await
        .expect("no new ledger before the timeout");
    assert_eq!(result.unwrap_err().to_string(), "stop");
    seen
}

#[tokio::test]
#[ignore = "needs network"]
async fn follows_in_order_and_saves_checkpoint() {
    let path = temp_checkpoint("follow");
    let seen = follow_until(&path, 65473815, 65473818).await;
    assert_eq!(seen, (65473815..=65473818).collect::<Vec<_>>());
    assert_eq!(checkpoint::load(&path).unwrap(), Some(65473817));
}

#[tokio::test]
#[ignore = "needs network"]
async fn resumes_after_checkpoint() {
    let path = temp_checkpoint("follow-resume");
    checkpoint::save(&path, 65473816).unwrap();
    let seen = follow_until(&path, 1, 65473818).await;
    assert_eq!(seen, [65473817, 65473818]);
    assert_eq!(checkpoint::load(&path).unwrap(), Some(65473817));
}

#[tokio::test]
#[ignore = "needs network"]
async fn catches_up_to_tip_and_handles_a_new_ledger() {
    let path = temp_checkpoint("follow-tip");
    let tip = find_tip(&connect().await).await;
    let seen = follow_until(&path, tip - 10, tip + 1).await;
    assert_eq!(seen, (tip - 10..=tip + 1).collect::<Vec<_>>());
    assert_eq!(checkpoint::load(&path).unwrap(), Some(tip));
}

#[tokio::test]
#[ignore = "needs network"]
async fn rerun_continues_without_gap_or_repeat() {
    let path = temp_checkpoint("follow-rerun");
    let tip = find_tip(&connect().await).await;

    let first = follow_until(&path, tip - 10, tip - 5).await;
    assert_eq!(first, (tip - 10..=tip - 5).collect::<Vec<_>>());
    assert_eq!(checkpoint::load(&path).unwrap(), Some(tip - 6));

    let second = follow_until(&path, 1, tip + 1).await;
    assert_eq!(second, (tip - 5..=tip + 1).collect::<Vec<_>>());
    assert_eq!(checkpoint::load(&path).unwrap(), Some(tip));
}
