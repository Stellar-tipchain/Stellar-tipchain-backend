use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

use crate::tips::TipError;

/// Centralised application error type.
///
/// Every variant maps to a specific HTTP status code and serialises to a
/// consistent JSON body of the shape `{ "error": "<message>" }`.
#[derive(Debug)]
pub enum AppError {
    /// 404 Not Found
    NotFound(String),
    /// 409 Conflict
    Conflict(String),
    /// 400 Bad Request
    BadRequest(String),
    /// 422 Unprocessable Entity
    UnprocessableEntity(String),
    /// 502 Bad Gateway
    BadGateway(String),
    /// 500 Internal Server Error
    ///
    /// The internal cause is logged but never exposed to the client.
    InternalServerError(String),
}

impl AppError {
    /// Construct an `InternalServerError`, logging the underlying cause.
    ///
    /// The cause is never returned to the client; a generic message is used.
    pub fn internal(cause: impl std::fmt::Display) -> Self {
        tracing::error!(error = %cause, "internal server error");
        AppError::InternalServerError("internal server error".to_string())
    }

    /// The HTTP status code associated with this error.
    pub fn status(&self) -> StatusCode {
        match self {
            AppError::NotFound(_) => StatusCode::NOT_FOUND,
            AppError::Conflict(_) => StatusCode::CONFLICT,
            AppError::BadRequest(_) => StatusCode::BAD_REQUEST,
            AppError::UnprocessableEntity(_) => StatusCode::UNPROCESSABLE_ENTITY,
            AppError::BadGateway(_) => StatusCode::BAD_GATEWAY,
            AppError::InternalServerError(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// The client-facing message for this error.
    ///
    /// For `InternalServerError` this is always a generic, sanitised message.
    pub fn message(&self) -> &str {
        match self {
            AppError::NotFound(msg)
            | AppError::Conflict(msg)
            | AppError::BadRequest(msg)
            | AppError::UnprocessableEntity(msg)
            | AppError::BadGateway(msg) => msg,
            AppError::InternalServerError(_) => "internal server error",
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message())
    }
}

impl std::error::Error for AppError {}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status();
        let message = self.message().to_string();
        (status, Json(json!({ "error": message }))).into_response()
    }
}

impl From<TipError> for AppError {
    fn from(err: TipError) -> Self {
        match err {
            TipError::InvalidInput(msg) => AppError::BadRequest(msg),
            TipError::CreatorNotFound => AppError::NotFound("creator not found".to_string()),
            TipError::TransactionNotFound => {
                AppError::UnprocessableEntity("transaction not found on network".to_string())
            }
            TipError::TransactionUnsuccessful => {
                AppError::UnprocessableEntity("transaction was not successful".to_string())
            }
            TipError::DuplicateTransaction => {
                AppError::Conflict("transaction already recorded".to_string())
            }
            TipError::StellarUnreachable(reason) => {
                tracing::error!(error = %reason, "stellar network unreachable");
                AppError::BadGateway("stellar network unreachable".to_string())
            }
            TipError::DatabaseError(err) => AppError::internal(err),
        }
    }
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        AppError::internal(err)
    }
}