use std::path::PathBuf;

use stellar_engine::{
    DataLake, Error, PUBNET_PASSPHRASE, PUBNET_URL, checkpoint, ledger_sequence, replay,
};

fn temp_checkpoint(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("stellar-engine-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

#[tokio::test]
#[ignore = "needs network"]
async fn replays_in_order_and_saves_checkpoint() {
    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE)
        .await
        .unwrap();
    let path = temp_checkpoint("replay");
    let mut seen = Vec::new();
    replay(&lake, 65473815..=65473819, 3, &path, async |meta| {
        seen.push(ledger_sequence(&meta));
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    assert_eq!(seen, (65473815..=65473819).collect::<Vec<_>>());
    assert_eq!(checkpoint::load(&path).unwrap(), Some(65473819));
}

#[tokio::test]
#[ignore = "needs network"]
async fn resumes_after_checkpoint() {
    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE)
        .await
        .unwrap();
    let path = temp_checkpoint("resume");
    checkpoint::save(&path, 65473816).unwrap();
    let mut seen = Vec::new();
    replay(&lake, 65473815..=65473818, 2, &path, async |meta| {
        seen.push(ledger_sequence(&meta));
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    assert_eq!(seen, vec![65473817, 65473818]);
}

#[tokio::test]
#[ignore = "needs network"]
async fn done_range_does_nothing() {
    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE)
        .await
        .unwrap();
    let path = temp_checkpoint("done");
    checkpoint::save(&path, 65473819).unwrap();
    let mut calls = 0;
    replay(&lake, 65473815..=65473819, 2, &path, async |_| {
        calls += 1;
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    assert_eq!(calls, 0);
}

#[derive(Debug)]
#[allow(dead_code)]
enum Crash {
    Engine(Error),
    At(u32),
}

impl From<Error> for Crash {
    fn from(e: Error) -> Self {
        Crash::Engine(e)
    }
}

#[tokio::test]
#[ignore = "needs network"]
async fn rerun_after_crash_resumes_at_crashed_ledger() {
    let lake = DataLake::connect(PUBNET_URL, PUBNET_PASSPHRASE)
        .await
        .unwrap();
    let path = temp_checkpoint("crash");

    let mut first = Vec::new();
    let result = replay(&lake, 65473815..=65473819, 3, &path, async |meta| {
        let seq = ledger_sequence(&meta);
        if seq == 65473817 {
            return Err(Crash::At(seq));
        }
        first.push(seq);
        Ok(())
    })
    .await;
    assert!(matches!(result, Err(Crash::At(65473817))));
    assert_eq!(first, vec![65473815, 65473816]);
    assert_eq!(checkpoint::load(&path).unwrap(), Some(65473816));

    let mut second = Vec::new();
    replay(&lake, 65473815..=65473819, 3, &path, async |meta| {
        second.push(ledger_sequence(&meta));
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    assert_eq!(second, vec![65473817, 65473818, 65473819]);
    assert_eq!(checkpoint::load(&path).unwrap(), Some(65473819));
}
