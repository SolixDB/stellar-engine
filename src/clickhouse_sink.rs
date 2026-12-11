use clickhouse::sql::Identifier;
use clickhouse::{Client, Row, RowOwned, RowWrite};
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::rows::Rows;
use crate::sink::Sink;

const SCHEMA: &str = include_str!("schema.sql");
const DATA_TABLES: [&str; 4] = ["ledgers", "transactions", "operations", "events"];

pub struct ClickHouseSink {
    client: Client,
}

#[derive(Row, Serialize, Deserialize)]
struct Checkpoint {
    ledger_sequence: u32,
}

impl ClickHouseSink {
    pub async fn connect(client: Client, database: &str) -> Result<Self> {
        client
            .query("CREATE DATABASE IF NOT EXISTS ?")
            .bind(Identifier(database))
            .execute()
            .await?;
        let client = client.with_database(database);
        for statement in SCHEMA.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            client.query(statement).execute().await?;
        }
        Ok(Self { client })
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    async fn checkpoint(&self) -> Result<Option<u32>> {
        Ok(self
            .client
            .query("SELECT maxOrNull(ledger_sequence) FROM checkpoint")
            .fetch_one::<Option<u32>>()
            .await?)
    }

    async fn insert<T: RowOwned + RowWrite>(&self, table: &str, rows: &[T]) -> Result<()> {
        if rows.is_empty() {
            return Ok(());
        }
        let mut insert = self.client.insert::<T>(table).await?;
        for row in rows {
            insert.write(row).await?;
        }
        Ok(insert.end().await?)
    }
}

impl Sink for ClickHouseSink {
    async fn start(&mut self) -> Result<Option<u32>> {
        let done = self.checkpoint().await?;
        for table in DATA_TABLES {
            let left_over: u64 = self
                .client
                .query("SELECT count() FROM ? WHERE ledger_sequence > ?")
                .bind(Identifier(table))
                .bind(done.unwrap_or(0))
                .fetch_one()
                .await?;
            if left_over > 0 {
                self.client
                    .query("DELETE FROM ? WHERE ledger_sequence > ?")
                    .bind(Identifier(table))
                    .bind(done.unwrap_or(0))
                    .execute()
                    .await?;
            }
        }
        Ok(done)
    }

    async fn write(&mut self, rows: &Rows, up_to: u32) -> Result<()> {
        self.insert("ledgers", &rows.ledgers).await?;
        self.insert("transactions", &rows.transactions).await?;
        self.insert("operations", &rows.operations).await?;
        self.insert("events", &rows.events).await?;
        self.insert(
            "checkpoint",
            &[Checkpoint {
                ledger_sequence: up_to,
            }],
        )
        .await
    }
}
