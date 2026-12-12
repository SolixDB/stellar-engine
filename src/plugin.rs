use async_trait::async_trait;
use stellar_xdr::LedgerCloseMeta;

use crate::error::Result;
use crate::rows::Rows;

#[async_trait]
pub trait Plugin: Send {
    fn name(&self) -> &str;

    async fn start(&mut self) -> Result<Option<u32>>;

    fn on_ledger(&mut self, meta: &LedgerCloseMeta, rows: &Rows) -> Result<()>;

    async fn commit(&mut self, up_to: u32) -> Result<()>;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::error::Error;

    #[derive(Default)]
    pub(crate) struct MemoryPlugin {
        pub(crate) stored: Rows,
        pub(crate) pending: Rows,
        pub(crate) checkpoint: Option<u32>,
        pub(crate) commits: Vec<(usize, u32)>,
        pub(crate) crash_on_commit: Option<usize>,
    }

    #[async_trait]
    impl Plugin for MemoryPlugin {
        fn name(&self) -> &str {
            "memory"
        }

        async fn start(&mut self) -> Result<Option<u32>> {
            let done = self.checkpoint.unwrap_or(0);
            self.pending = Rows::default();
            self.stored.ledgers.retain(|r| r.ledger_sequence <= done);
            self.stored
                .transactions
                .retain(|r| r.ledger_sequence <= done);
            self.stored.operations.retain(|r| r.ledger_sequence <= done);
            self.stored.events.retain(|r| r.ledger_sequence <= done);
            Ok(self.checkpoint)
        }

        fn on_ledger(&mut self, _meta: &LedgerCloseMeta, rows: &Rows) -> Result<()> {
            self.pending.extend(rows);
            Ok(())
        }

        async fn commit(&mut self, up_to: u32) -> Result<()> {
            let rows = std::mem::take(&mut self.pending);
            self.stored.extend(&rows);
            self.commits.push((rows.ledger_count(), up_to));
            if self.crash_on_commit == Some(self.commits.len()) {
                return Err(Error::InvalidConfig("crash before checkpoint".into()));
            }
            self.checkpoint = Some(up_to);
            Ok(())
        }
    }
}
