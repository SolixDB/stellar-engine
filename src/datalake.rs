use std::time::Duration;

use bytes::Bytes;
use reqwest::{Client, StatusCode};
use stellar_xdr::LedgerCloseMetaBatch;

use crate::config::DataLakeConfig;
use crate::decode::decode_batch;
use crate::error::{Error, Result};
use crate::layout::{batch_range, object_key};

pub const PUBNET_URL: &str =
    "https://aws-public-blockchain.s3.us-east-2.amazonaws.com/v1.1/stellar/ledgers/pubnet";
pub const PUBNET_PASSPHRASE: &str = "Public Global Stellar Network ; September 2015";

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

pub struct DataLake {
    client: Client,
    base_url: String,
    config: DataLakeConfig,
}

impl DataLake {
    pub async fn connect(base_url: impl Into<String>, network_passphrase: &str) -> Result<Self> {
        let client = Client::builder().timeout(REQUEST_TIMEOUT).build()?;
        let base_url = base_url.into().trim_end_matches('/').to_string();
        let body = get(&client, &base_url, ".config.json").await?;
        let config = DataLakeConfig::from_json(&body, network_passphrase)?;
        Ok(Self {
            client,
            base_url,
            config,
        })
    }

    pub fn config(&self) -> &DataLakeConfig {
        &self.config
    }

    pub fn object_key(&self, ledger: u32) -> String {
        object_key(&self.config, ledger)
    }

    pub async fn fetch_compressed(&self, ledger: u32) -> Result<Bytes> {
        get(&self.client, &self.base_url, &self.object_key(ledger)).await
    }

    pub async fn fetch_batch(&self, ledger: u32) -> Result<LedgerCloseMetaBatch> {
        let compressed = self.fetch_compressed(ledger).await?;
        let batch = tokio::task::spawn_blocking(move || decode_batch(&compressed)).await??;

        let expected = batch_range(&self.config, ledger);
        let got = (batch.start_sequence, batch.end_sequence);
        if got != expected {
            return Err(Error::UnexpectedBatch {
                key: self.object_key(ledger),
                expected,
                got,
            });
        }
        Ok(batch)
    }
}

async fn get(client: &Client, base_url: &str, key: &str) -> Result<Bytes> {
    let response = client.get(format!("{base_url}/{key}")).send().await?;
    if response.status() == StatusCode::NOT_FOUND {
        return Err(Error::NotFound { key: key.into() });
    }
    Ok(response.error_for_status()?.bytes().await?)
}
