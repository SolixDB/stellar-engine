use std::path::{Path, PathBuf};

use stellar_engine::{
    DataLake, PUBNET_PASSPHRASE, PUBNET_URL, checkpoint, follow, ledger_sequence,
};

fn temp_checkpoint(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("stellar-engine-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

async fn follow_until(path: &Path, start: u32, last: u32) -> Vec<u32> {
    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE)
        .await
        .unwrap();
    let mut seen = Vec::new();
    let result = follow(&lake, start, 4, path, async |meta| {
        let seq = ledger_sequence(&meta);
        seen.push(seq);
        anyhow::ensure!(seq < last, "stop");
        Ok(())
    })
    .await;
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
