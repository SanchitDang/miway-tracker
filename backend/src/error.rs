//! Errors that can be returned to API clients.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use thiserror::Error;

/// The messages are public, so they must not contain internal details.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ApiError {
    #[error("This address does not exist.")]
    NotFound,
    #[error("This address does not support that method.")]
    MethodNotAllowed,
}

impl ApiError {
    // Each `match` must cover every variant. Adding an error without choosing
    // its status and code is therefore a compile error.
    fn status(self) -> StatusCode {
        match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::NotFound => "NOT_FOUND",
            Self::MethodNotAllowed => "METHOD_NOT_ALLOWED",
        }
    }

    fn retryable(self) -> bool {
        match self {
            Self::NotFound | Self::MethodNotAllowed => false,
        }
    }
}

#[derive(Serialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Serialize)]
struct ErrorDetail {
    code: &'static str,
    message: String,
    retryable: bool,
}

/// Lets handlers return `Result<T, ApiError>`: Axum calls this to turn the
/// error into a response.
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = ErrorBody {
            error: ErrorDetail {
                code: self.code(),
                message: self.to_string(),
                retryable: self.retryable(),
            },
        };
        (self.status(), Json(body)).into_response()
    }
}
