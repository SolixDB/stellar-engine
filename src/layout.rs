use crate::config::DataLakeConfig;

const FILE_SUFFIX: &str = ".xdr.zst";

pub fn object_key(config: &DataLakeConfig, ledger: u32) -> String {
    let (start, end) = batch_range(config, ledger);
    let mut key = String::new();

    // TODO: confirm against Galexie that 1 batch per partition means no folder.
    if config.batches_per_partition > 1 {
        let (p_start, p_end) = range(ledger, config.ledgers_per_partition());
        key.push_str(&format!("{}--{p_start}-{p_end}/", prefix(p_start)));
    }

    key.push_str(&format!("{}--{start}", prefix(start)));
    if start != end {
        key.push_str(&format!("-{end}"));
    }
    key.push_str(FILE_SUFFIX);
    key
}

pub fn batch_range(config: &DataLakeConfig, ledger: u32) -> (u32, u32) {
    range(ledger, config.ledgers_per_batch)
}

fn range(ledger: u32, size: u32) -> (u32, u32) {
    let start = ledger - ledger % size;
    // Saturates only for ranges that would run past u32::MAX.
    (start, start.saturating_add(size - 1))
}

fn prefix(start: u32) -> String {
    format!("{:08X}", u32::MAX - start)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(ledgers_per_batch: u32, batches_per_partition: u32) -> DataLakeConfig {
        DataLakeConfig {
            network_passphrase: "Public Global Stellar Network ; September 2015".into(),
            version: "1.0".into(),
            compression: "zstd".into(),
            ledgers_per_batch,
            batches_per_partition,
        }
    }

    fn pubnet() -> DataLakeConfig {
        config(1, 64000)
    }

    #[test]
    fn matches_fixture() {
        assert_eq!(
            object_key(&pubnet(), 65473815),
            "FC18F9FF--65472000-65535999/FC18F2E8--65473815.xdr.zst"
        );
    }

    #[test]
    fn first_ledger_of_partition() {
        assert_eq!(
            object_key(&pubnet(), 65472000),
            "FC18F9FF--65472000-65535999/FC18F9FF--65472000.xdr.zst"
        );
    }

    #[test]
    fn last_ledger_of_partition() {
        assert_eq!(
            object_key(&pubnet(), 65535999),
            "FC18F9FF--65472000-65535999/FC180000--65535999.xdr.zst"
        );
    }

    #[test]
    fn next_partition() {
        assert_eq!(
            object_key(&pubnet(), 65536000),
            "FC17FFFF--65536000-65599999/FC17FFFF--65536000.xdr.zst"
        );
    }

    #[test]
    fn multi_ledger_batch() {
        let config = config(64, 10);
        assert_eq!(batch_range(&config, 100), (64, 127));
        assert_eq!(
            object_key(&config, 100),
            "FFFFFFFF--0-639/FFFFFFBF--64-127.xdr.zst"
        );
    }

    #[test]
    fn no_partition_dir() {
        assert_eq!(
            object_key(&config(1, 1), 65473815),
            "FC18F2E8--65473815.xdr.zst"
        );
    }

    #[test]
    fn last_ledger_does_not_overflow() {
        assert_eq!(
            batch_range(&config(64000, 1), u32::MAX),
            (4294912000, u32::MAX)
        );
    }
}
