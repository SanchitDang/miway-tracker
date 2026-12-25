//! Downloads MiWay's schedule, only when it has changed.

use std::time::Duration;

use reqwest::{Client, Response, StatusCode, header};
use thiserror::Error;

pub const MIWAY_STATIC_URL: &str = "https://www.miapp.ca/GTFS/google_transit.zip";

/// The real file is about 13 MB. The limit protects a small server's memory.
const MAX_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum DownloadError {
    #[error("the schedule download failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("MiWay answered with status {0}")]
    Status(StatusCode),
    #[error("the schedule file is larger than {MAX_BYTES} bytes")]
    TooLarge,
}

#[derive(Debug)]
pub enum Download {
    Unchanged,
    New {
        bytes: Vec<u8>,
        etag: Option<String>,
    },
}

pub struct StaticFeedClient {
    http: Client,
    url: String,
}

impl StaticFeedClient {
    pub fn new(url: &str) -> Result<Self, DownloadError> {
        let http = Client::builder()
            .user_agent("transit-tracker/0.1")
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(120))
            .build()?;
        Ok(Self {
            http,
            url: url.to_owned(),
        })
    }

    /// Sends the `ETag` of the file we already have. If it still matches, MiWay
    /// answers 304 with no body and the 13 MB download is skipped.
    pub async fn download(&self, known_etag: Option<&str>) -> Result<Download, DownloadError> {
        let mut request = self.http.get(&self.url);
        if let Some(etag) = known_etag {
            request = request.header(header::IF_NONE_MATCH, etag);
        }
        // Each `.await` lets the thread serve other requests while it waits.
        let response = request.send().await?;
        match response.status() {
            StatusCode::NOT_MODIFIED => Ok(Download::Unchanged),
            StatusCode::OK => {
                let etag = response
                    .headers()
                    .get(header::ETAG)
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned);
                let bytes = read_limited(response, MAX_BYTES).await?;
                Ok(Download::New { bytes, etag })
            }
            status => Err(DownloadError::Status(status)),
        }
    }
}

async fn read_limited(mut response: Response, limit: usize) -> Result<Vec<u8>, DownloadError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len() + chunk.len() > limit {
            return Err(DownloadError::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
