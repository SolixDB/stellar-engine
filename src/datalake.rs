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
const FIRST_BACKOFF: Duration = Duration::from_secs(1);
const MAX_RETRIES: u32 = 5;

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
    let mut retries = 0;
    loop {
        match get_once(client, base_url, key).await {
            Err(e) if retries < MAX_RETRIES && is_transient(&e) => {
                tokio::time::sleep(backoff(retries)).await;
                retries += 1;
            }
            result => return result,
        }
    }
}

async fn get_once(client: &Client, base_url: &str, key: &str) -> Result<Bytes> {
    let response = client.get(format!("{base_url}/{key}")).send().await?;
    if response.status() == StatusCode::NOT_FOUND {
        return Err(Error::NotFound { key: key.into() });
    }
    Ok(response.error_for_status()?.bytes().await?)
}

fn is_transient(error: &Error) -> bool {
    match error {
        Error::Http(e) => {
            e.is_timeout()
                || e.is_request()
                || e.is_body()
                || e.status().is_some_and(|s| s.is_server_error())
        }
        _ => false,
    }
}

fn backoff(retries: u32) -> Duration {
    FIRST_BACKOFF * 2u32.pow(retries)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread::JoinHandle;

    use super::*;

    pub(crate) const CONFIG: &str = r#"{"networkPassphrase":"Public Global Stellar Network ; September 2015","version":"1.0","compression":"zstd","ledgersPerBatch":1,"batchesPerPartition":64000}"#;

    pub(crate) enum Reply {
        Status(u16),
        Body(&'static [u8]),
        Drop,
        Hang,
    }

    pub(crate) fn serve(replies: Vec<Reply>) -> (String, JoinHandle<usize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let count = replies.len();
            for reply in replies {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0; 4096];
                let _ = stream.read(&mut buf);
                let (code, body) = match reply {
                    Reply::Status(code) => (code, &b"ok"[..]),
                    Reply::Body(body) => (200, body),
                    Reply::Drop => continue,
                    Reply::Hang => {
                        std::thread::sleep(Duration::from_millis(300));
                        continue;
                    }
                };
                let head = format!(
                    "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(body).unwrap();
            }
            count
        });
        (url, handle)
    }

    fn quick_client() -> Client {
        Client::builder()
            .timeout(Duration::from_millis(100))
            .build()
            .unwrap()
    }

    async fn error_from(reply: Reply) -> Error {
        let (url, server) = serve(vec![reply]);
        let error = get_once(&quick_client(), &url, "key").await.unwrap_err();
        server.join().unwrap();
        error
    }

    async fn refused() -> Error {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        drop(listener);
        get_once(&quick_client(), &url, "key").await.unwrap_err()
    }

    #[tokio::test]
    async fn which_errors_are_retried() {
        let cases = [
            ("timeout", error_from(Reply::Hang).await, true),
            ("dropped connection", error_from(Reply::Drop).await, true),
            ("refused connection", refused().await, true),
            ("500", error_from(Reply::Status(500)).await, true),
            ("502", error_from(Reply::Status(502)).await, true),
            ("503", error_from(Reply::Status(503)).await, true),
            ("400", error_from(Reply::Status(400)).await, false),
            ("403", error_from(Reply::Status(403)).await, false),
            ("404", error_from(Reply::Status(404)).await, false),
            (
                "decompress",
                Error::Decompress(std::io::Error::other("bad zstd")),
                false,
            ),
            ("xdr", Error::Xdr(stellar_xdr::Error::Invalid), false),
            (
                "unexpected batch",
                Error::UnexpectedBatch {
                    key: "key".into(),
                    expected: (1, 1),
                    got: (2, 2),
                },
                false,
            ),
            (
                "config parse",
                Error::ConfigParse(serde_json::from_str::<u32>("x").unwrap_err()),
                false,
            ),
            (
                "wrong network",
                Error::WrongNetwork {
                    expected: "a".into(),
                    got: "b".into(),
                },
                false,
            ),
        ];
        for (name, error, retried) in cases {
            assert_eq!(is_transient(&error), retried, "{name}: {error:?}");
        }
    }

    #[test]
    fn backoff_doubles() {
        let waits: Vec<u64> = (0..MAX_RETRIES).map(|r| backoff(r).as_secs()).collect();
        assert_eq!(waits, [1, 2, 4, 8, 16]);
    }

    #[tokio::test]
    async fn retries_after_server_error() {
        let (url, server) = serve(vec![Reply::Status(503), Reply::Status(200)]);
        let body = get(&Client::new(), &url, "key").await.unwrap();
        assert_eq!(&body[..], b"ok");
        assert_eq!(server.join().unwrap(), 2);
    }

    #[tokio::test]
    async fn retries_after_dropped_connection() {
        let (url, server) = serve(vec![Reply::Drop, Reply::Status(200)]);
        let body = get(&Client::new(), &url, "key").await.unwrap();
        assert_eq!(&body[..], b"ok");
        assert_eq!(server.join().unwrap(), 2);
    }

    #[tokio::test]
    async fn retries_after_timeout() {
        let (url, server) = serve(vec![Reply::Hang, Reply::Status(200)]);
        let body = get(&quick_client(), &url, "key").await.unwrap();
        assert_eq!(&body[..], b"ok");
        assert_eq!(server.join().unwrap(), 2);
    }

    #[tokio::test]
    async fn not_found_is_not_retried() {
        let (url, server) = serve(vec![Reply::Status(404)]);
        let result = get(&Client::new(), &url, "key").await;
        assert!(matches!(result, Err(Error::NotFound { .. })));
        assert_eq!(server.join().unwrap(), 1);
    }

    #[tokio::test]
    async fn client_error_is_not_retried() {
        let (url, server) = serve(vec![Reply::Status(403)]);
        let result = get(&Client::new(), &url, "key").await;
        assert!(matches!(result, Err(Error::Http(_))));
        assert_eq!(server.join().unwrap(), 1);
    }

    #[tokio::test]
    async fn decode_error_is_not_retried() {
        let (url, server) = serve(vec![
            Reply::Body(CONFIG.as_bytes()),
            Reply::Body(b"not zstd"),
        ]);
        let lake = DataLake::connect(url, PUBNET_PASSPHRASE).await.unwrap();
        let result = lake.fetch_batch(65473815).await;
        assert!(matches!(result, Err(Error::Decompress(_))));
        assert_eq!(server.join().unwrap(), 2);
    }
}
