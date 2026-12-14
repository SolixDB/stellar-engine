use async_trait::async_trait;
use clickhouse::{Client, Row};
use serde::{Deserialize, Serialize};
use stellar_xdr::LedgerCloseMeta;

use crate::addresses::addresses;
use crate::clickhouse_plugin::{checkpoint, delete_above, insert, open, save_checkpoint};
use crate::error::Result;
use crate::plugin::Plugin;
use crate::rows::Rows;

/// One `address_activity` row: an address a transaction touched, and how.
#[derive(Debug, Clone, PartialEq, Eq, Row, Serialize, Deserialize)]
pub struct ActivityRow {
    pub address: String,
    pub ledger_sequence: u32,
    pub transaction_index: u32,
    pub operation_index: Option<u32>,
    pub role: String,
}

pub struct AddressIndexPlugin {
    client: Client,
    network_id: [u8; 32],
    pending: Vec<ActivityRow>,
}

impl AddressIndexPlugin {
    pub async fn connect(client: Client, database: &str, network_id: [u8; 32]) -> Result<Self> {
        Ok(Self {
            client: open(client, database).await?,
            network_id,
            pending: Vec::new(),
        })
    }

    pub fn client(&self) -> &Client {
        &self.client
    }
}

#[async_trait]
impl Plugin for AddressIndexPlugin {
    fn name(&self) -> &str {
        "address_index"
    }

    async fn start(&mut self) -> Result<Option<u32>> {
        self.pending.clear();
        let done = checkpoint(&self.client, self.name()).await?;
        delete_above(&self.client, "address_activity", done.unwrap_or(0)).await?;
        Ok(done)
    }

    fn on_ledger(&mut self, meta: &LedgerCloseMeta, rows: &Rows) -> Result<()> {
        let found = addresses(meta, rows, self.network_id)?;
        self.pending.extend(found.into_iter().map(|a| ActivityRow {
            address: a.address,
            ledger_sequence: a.ledger_sequence,
            transaction_index: a.transaction_index,
            operation_index: a.operation_index,
            role: a.role.as_str().to_string(),
        }));
        Ok(())
    }

    async fn commit(&mut self, up_to: u32) -> Result<()> {
        let rows = std::mem::take(&mut self.pending);
        insert(&self.client, "address_activity", &rows).await?;
        save_checkpoint(&self.client, self.name(), up_to).await
    }
}
