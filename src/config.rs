use serde::Deserialize;

use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataLakeConfig {
    pub network_passphrase: String,
    pub version: String,
    pub compression: String,
    pub ledgers_per_batch: u32,
    pub batches_per_partition: u32,
}

impl DataLakeConfig {
    pub fn from_json(bytes: &[u8], network_passphrase: &str) -> Result<Self> {
        let config: Self = serde_json::from_slice(bytes)?;
        config.validate(network_passphrase)?;
        Ok(config)
    }

    pub fn ledgers_per_partition(&self) -> u32 {
        // Cannot overflow: checked in `validate`.
        self.ledgers_per_batch * self.batches_per_partition
    }

    fn validate(&self, network_passphrase: &str) -> Result<()> {
        if self.network_passphrase != network_passphrase {
            return Err(Error::WrongNetwork {
                expected: network_passphrase.into(),
                got: self.network_passphrase.clone(),
            });
        }
        if self.compression != "zstd" {
            return Err(Error::InvalidConfig(format!(
                "unsupported compression {:?}, expected \"zstd\"",
                self.compression
            )));
        }
        if self.ledgers_per_batch == 0 || self.batches_per_partition == 0 {
            return Err(Error::InvalidConfig(
                "ledgersPerBatch and batchesPerPartition must be non-zero".into(),
            ));
        }
        if self
            .ledgers_per_batch
            .checked_mul(self.batches_per_partition)
            .is_none()
        {
            return Err(Error::InvalidConfig(
                "ledgersPerBatch * batchesPerPartition overflows u32".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datalake::PUBNET_PASSPHRASE;

    const PUBNET: &str = r#"{"networkPassphrase":"Public Global Stellar Network ; September 2015","version":"1.0","compression":"zstd","ledgersPerBatch":1,"batchesPerPartition":64000}"#;

    #[test]
    fn parses_pubnet_config() {
        let config = DataLakeConfig::from_json(PUBNET.as_bytes(), PUBNET_PASSPHRASE).unwrap();
        assert_eq!(config.network_passphrase, PUBNET_PASSPHRASE);
        assert_eq!(config.ledgers_per_batch, 1);
        assert_eq!(config.batches_per_partition, 64000);
        assert_eq!(config.ledgers_per_partition(), 64000);
    }

    #[test]
    fn rejects_zero_batch_size() {
        let json = PUBNET.replace(r#""ledgersPerBatch":1"#, r#""ledgersPerBatch":0"#);
        assert!(matches!(
            DataLakeConfig::from_json(json.as_bytes(), PUBNET_PASSPHRASE),
            Err(Error::InvalidConfig(_))
        ));
    }

    #[test]
    fn rejects_unknown_compression() {
        let json = PUBNET.replace(r#""zstd""#, r#""gzip""#);
        assert!(matches!(
            DataLakeConfig::from_json(json.as_bytes(), PUBNET_PASSPHRASE),
            Err(Error::InvalidConfig(_))
        ));
    }

    #[test]
    fn rejects_wrong_network() {
        assert!(matches!(
            DataLakeConfig::from_json(PUBNET.as_bytes(), "Test SDF Network ; September 2015"),
            Err(Error::WrongNetwork { .. })
        ));
    }
}
