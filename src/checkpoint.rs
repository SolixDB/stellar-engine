use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::error::{Error, Result};

const SAVE_INTERVAL: Duration = Duration::from_secs(1);

pub fn load(path: &Path) -> Result<Option<u32>> {
    let contents = match std::fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(Error::CheckpointRead {
                path: path.into(),
                source,
            });
        }
    };
    let ledger = contents
        .trim()
        .parse()
        .map_err(|_| Error::InvalidCheckpoint {
            path: path.into(),
            contents: contents.clone(),
        })?;
    Ok(Some(ledger))
}

pub fn save(path: &Path, ledger: u32) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let write_error = |source| Error::CheckpointWrite {
        path: path.into(),
        source,
    };
    let mut file = File::create(&tmp).map_err(write_error)?;
    file.write_all(format!("{ledger}\n").as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(write_error)?;
    std::fs::rename(&tmp, path).map_err(write_error)?;
    sync_dir(path).map_err(write_error)
}

#[cfg(unix)]
fn sync_dir(path: &Path) -> std::io::Result<()> {
    let dir = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
fn sync_dir(_: &Path) -> std::io::Result<()> {
    Ok(())
}

pub struct Saver {
    path: PathBuf,
    pending: Option<u32>,
    saved_at: Instant,
}

impl Saver {
    pub fn new(path: &Path) -> Self {
        Self {
            path: path.into(),
            pending: None,
            saved_at: Instant::now(),
        }
    }

    pub fn done(&mut self, ledger: u32) -> Result<()> {
        self.pending = Some(ledger);
        if self.saved_at.elapsed() >= SAVE_INTERVAL {
            self.flush()?;
        }
        Ok(())
    }

    pub fn flush(&mut self) -> Result<()> {
        if let Some(ledger) = self.pending {
            save(&self.path, ledger)?;
            self.pending = None;
            self.saved_at = Instant::now();
        }
        Ok(())
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str, contents: Option<&str>) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("stellar-engine-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        if let Some(contents) = contents {
            std::fs::write(&path, contents).unwrap();
        }
        path
    }

    #[test]
    fn missing_file_is_none() {
        let path = temp_file("missing", None);
        assert_eq!(load(&path).unwrap(), None);
    }

    #[test]
    fn reads_ledger() {
        let path = temp_file("ledger", Some("65473815\n"));
        assert_eq!(load(&path).unwrap(), Some(65473815));
    }

    #[test]
    fn rejects_garbage() {
        let path = temp_file("garbage", Some("not a ledger"));
        assert!(matches!(load(&path), Err(Error::InvalidCheckpoint { .. })));
    }

    #[test]
    fn save_then_load() {
        let path = temp_file("save", None);
        save(&path, 65473815).unwrap();
        assert_eq!(load(&path).unwrap(), Some(65473815));
    }

    #[test]
    fn save_overwrites() {
        let path = temp_file("overwrite", Some("1\n"));
        save(&path, 2).unwrap();
        assert_eq!(load(&path).unwrap(), Some(2));
    }

    #[test]
    fn save_leaves_no_temp_file() {
        let path = temp_file("no-temp", None);
        save(&path, 7).unwrap();
        let mut tmp = path.into_os_string();
        tmp.push(".tmp");
        assert!(!PathBuf::from(tmp).exists());
    }

    #[test]
    fn save_into_missing_dir_fails() {
        let path = temp_file("no-dir", None).join("checkpoint");
        assert!(matches!(save(&path, 7), Err(Error::CheckpointWrite { .. })));
    }

    #[test]
    fn load_dir_fails() {
        let path = temp_file("dir", None);
        let _ = std::fs::create_dir(&path);
        assert!(matches!(load(&path), Err(Error::CheckpointRead { .. })));
    }

    #[test]
    fn saver_waits_then_flushes() {
        let path = temp_file("saver", None);
        let mut saver = Saver::new(&path);
        saver.done(1).unwrap();
        saver.done(2).unwrap();
        assert_eq!(load(&path).unwrap(), None);
        saver.flush().unwrap();
        assert_eq!(load(&path).unwrap(), Some(2));
    }

    #[test]
    fn saver_saves_after_interval() {
        let path = temp_file("saver-interval", None);
        let mut saver = Saver::new(&path);
        saver.saved_at -= SAVE_INTERVAL;
        saver.done(3).unwrap();
        assert_eq!(load(&path).unwrap(), Some(3));
    }

    #[test]
    fn saver_flushes_on_drop() {
        let path = temp_file("saver-drop", None);
        let mut saver = Saver::new(&path);
        saver.done(4).unwrap();
        drop(saver);
        assert_eq!(load(&path).unwrap(), Some(4));
    }
}
