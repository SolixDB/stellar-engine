use async_trait::async_trait;
use clickhouse::sql::Identifier;
use clickhouse::{Client, Row, RowOwned, RowWrite};
use serde::{Deserialize, Serialize};
use stellar_xdr::LedgerCloseMeta;

use crate::error::Result;
use crate::plugin::Plugin;
use crate::rows::Rows;

const SCHEMA: &str = include_str!("schema.sql");
const DATA_TABLES: [&str; 4] = ["ledgers", "transactions", "operations", "events"];

pub struct ClickHousePlugin {
    client: Client,
    pending: Rows,
}

#[derive(Row, Serialize, Deserialize)]
struct Checkpoint {
    plugin: String,
    ledger_sequence: u32,
}

/// Creates `database` and every table in `schema.sql`, then returns a client bound to it.
pub(crate) async fn open(client: Client, database: &str) -> Result<Client> {
    client
        .query("CREATE DATABASE IF NOT EXISTS ?")
        .bind(Identifier(database))
        .execute()
        .await?;
    let client = client.with_database(database);
    for statement in SCHEMA.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        client.query(statement).execute().await?;
    }
    Ok(client)
}

pub(crate) async fn checkpoint(client: &Client, plugin: &str) -> Result<Option<u32>> {
    Ok(client
        .query("SELECT maxOrNull(ledger_sequence) FROM checkpoint WHERE plugin = ?")
        .bind(plugin)
        .fetch_one::<Option<u32>>()
        .await?)
}

pub(crate) async fn save_checkpoint(client: &Client, plugin: &str, up_to: u32) -> Result<()> {
    let row = Checkpoint {
        plugin: plugin.to_string(),
        ledger_sequence: up_to,
    };
    insert(client, "checkpoint", &[row]).await
}

/// Deletes rows a crashed run wrote past the checkpoint.
pub(crate) async fn delete_above(client: &Client, table: &str, done: u32) -> Result<()> {
    let left_over: u64 = client
        .query("SELECT count() FROM ? WHERE ledger_sequence > ?")
        .bind(Identifier(table))
        .bind(done)
        .fetch_one()
        .await?;
    if left_over > 0 {
        client
            .query("DELETE FROM ? WHERE ledger_sequence > ?")
            .bind(Identifier(table))
            .bind(done)
            .execute()
            .await?;
    }
    Ok(())
}

pub(crate) async fn insert<T: RowOwned + RowWrite>(
    client: &Client,
    table: &str,
    rows: &[T],
) -> Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut insert = client.insert::<T>(table).await?;
    for row in rows {
        insert.write(row).await?;
    }
    Ok(insert.end().await?)
}

impl ClickHousePlugin {
    pub async fn connect(client: Client, database: &str) -> Result<Self> {
        Ok(Self {
            client: open(client, database).await?,
            pending: Rows::default(),
        })
    }

    pub fn client(&self) -> &Client {
        &self.client
    }
}

#[async_trait]
impl Plugin for ClickHousePlugin {
    fn name(&self) -> &str {
        "clickhouse"
    }

    async fn start(&mut self) -> Result<Option<u32>> {
        self.pending = Rows::default();
        let done = checkpoint(&self.client, self.name()).await?;
        for table in DATA_TABLES {
            delete_above(&self.client, table, done.unwrap_or(0)).await?;
        }
        Ok(done)
    }

    fn on_ledger(&mut self, _meta: &LedgerCloseMeta, rows: &Rows) -> Result<()> {
        self.pending.extend(rows);
        Ok(())
    }

    async fn commit(&mut self, up_to: u32) -> Result<()> {
        let rows = std::mem::take(&mut self.pending);
        insert(&self.client, "ledgers", &rows.ledgers).await?;
        insert(&self.client, "transactions", &rows.transactions).await?;
        insert(&self.client, "operations", &rows.operations).await?;
        insert(&self.client, "events", &rows.events).await?;
        save_checkpoint(&self.client, self.name(), up_to).await
    }
}
