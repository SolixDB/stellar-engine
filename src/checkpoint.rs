use std::io::ErrorKind;
use std::path::Path;

use crate::error::{Error, Result};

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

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
}
