use std::future::Future;

use crate::error::Result;
use crate::rows::Rows;

pub trait Sink {
    fn start(&mut self) -> impl Future<Output = Result<Option<u32>>> + Send;

    fn write(&mut self, rows: &Rows, up_to: u32) -> impl Future<Output = Result<()>> + Send;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::error::Error;

    #[derive(Default)]
    pub(crate) struct MemorySink {
        pub(crate) stored: Rows,
        pub(crate) checkpoint: Option<u32>,
        pub(crate) writes: Vec<(usize, u32)>,
        pub(crate) crash_on_write: Option<usize>,
    }

    impl Sink for MemorySink {
        async fn start(&mut self) -> Result<Option<u32>> {
            let done = self.checkpoint.unwrap_or(0);
            self.stored.ledgers.retain(|r| r.ledger_sequence <= done);
            self.stored
                .transactions
                .retain(|r| r.ledger_sequence <= done);
            self.stored.operations.retain(|r| r.ledger_sequence <= done);
            self.stored.events.retain(|r| r.ledger_sequence <= done);
            Ok(self.checkpoint)
        }

        async fn write(&mut self, rows: &Rows, up_to: u32) -> Result<()> {
            self.stored.ledgers.extend_from_slice(&rows.ledgers);
            self.stored
                .transactions
                .extend_from_slice(&rows.transactions);
            self.stored.operations.extend_from_slice(&rows.operations);
            self.stored.events.extend_from_slice(&rows.events);
            self.writes.push((rows.ledger_count(), up_to));
            if self.crash_on_write == Some(self.writes.len()) {
                return Err(Error::InvalidConfig("crash before checkpoint".into()));
            }
            self.checkpoint = Some(up_to);
            Ok(())
        }
    }
}
