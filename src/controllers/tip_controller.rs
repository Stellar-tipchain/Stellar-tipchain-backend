use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde_json::json;

use crate::db::connection::AppState;
use crate::errors::AppError;
use crate::models::tip::{CreateTipRequest, Tip};
use crate::services::tip_service;

pub async fn create_tip(
    State(state): State<AppState>,
    Json(body): Json<CreateTipRequest>,
) -> Result<impl IntoResponse, AppError> {
    let tip = tip_service::create_tip(&state, body).await?;
    Ok((StatusCode::CREATED, Json(json!(tip))))
}

pub async fn list_tips(
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let creator_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM creators WHERE username = $1)")
            .bind(&username)
            .fetch_one(&state.db)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "database error while checking creator existence");
                AppError::InternalServerError("internal server error".into())
            })?;

    if !creator_exists {
        return Err(AppError::NotFound("creator not found".into()));
    }

    let tips = sqlx::query_as::<_, Tip>(
        "SELECT * FROM tips WHERE creator_username = $1 ORDER BY created_at DESC",
    )
    .bind(&username)
    .fetch_all(&state.db)
    .await
    .map_err(|err| {
        tracing::error!(error = %err, "database error while listing tips");
        AppError::InternalServerError("internal server error".into())
    })?;

    Ok((StatusCode::OK, Json(json!(tips))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controllers::creator_controller::create_creator;
    use crate::models::creator::CreateCreatorRequest;
    use crate::services::stellar_service::StellarService;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn valid_wallet() -> String {
        format!("G{}", "A".repeat(55))
    }

    #[sqlx::test]
    async fn create_tip_for_unknown_creator_returns_404(pool: sqlx::PgPool) {
        let state = AppState {
            db: pool,
            stellar: StellarService::with_base_url("http://127.0.0.1:1"),
        };

        let resp = create_tip(
            State(state),
            Json(CreateTipRequest {
                username: "nobody".into(),
                amount: "5".into(),
                transaction_hash: "abc123".into(),
            }),
        )
        .await
        .unwrap_or_else(|e| e.into_response());
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    #[sqlx::test]
    async fn create_tip_end_to_end_returns_201_and_lists_it(pool: sqlx::PgPool) {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/transactions/abc123"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"successful": true})),
            )
            .mount(&server)
            .await;

        let state = AppState {
            db: pool,
            stellar: StellarService::with_base_url(&server.uri()),
        };

        create_creator(
            State(state.clone()),
            Json(CreateCreatorRequest {
                username: "alice".into(),
                wallet_address: valid_wallet(),
            }),
        )
        .await;

        let create_resp = create_tip(
            State(state.clone()),
            Json(CreateTipRequest {
                username: "alice".into(),
                amount: "10.5".into(),
                transaction_hash: "abc123".into(),
            }),
        )
        .await
        .unwrap_or_else(|e| e.into_response());
        assert_eq!(create_resp.status(), StatusCode::CREATED);

        let list_resp = list_tips(State(state), Path("alice".into()))
            .await
            .unwrap_or_else(|e| e.into_response());
        assert_eq!(list_resp.status(), StatusCode::OK);
    }
}
