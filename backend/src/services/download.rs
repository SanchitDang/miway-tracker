//! Downloads with a time limit and a size limit.

use std::time::Duration;

use reqwest::{Client, Response, StatusCode};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DownloadError {
    #[error("the download failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("MiWay answered with status {0}")]
    Status(StatusCode),
    #[error("the file is larger than {0} bytes")]
    TooLarge(usize),
}

pub fn client(timeout: Duration) -> Result<Client, DownloadError> {
    Ok(Client::builder()
        .user_agent("transit-tracker/0.1")
        .connect_timeout(timeout.min(Duration::from_secs(10)))
        .timeout(timeout)
        .build()?)
}

pub async fn get(client: &Client, url: &str, limit: usize) -> Result<Vec<u8>, DownloadError> {
    let response = client.get(url).send().await?;
    match response.status() {
        StatusCode::OK => read_limited(response, limit).await,
        status => Err(DownloadError::Status(status)),
    }
}

/// Stops as soon as the limit is passed, to protect a small server's memory.
pub async fn read_limited(mut response: Response, limit: usize) -> Result<Vec<u8>, DownloadError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len() + chunk.len() > limit {
            return Err(DownloadError::TooLarge(limit));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
