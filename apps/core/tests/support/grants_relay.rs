//! A relay that knows one share and nothing else, for the unit tests of the service.
#![allow(clippy::unwrap_used)]

use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;

/// Its address. No link comes about.
pub async fn relay(grant: &'static str) -> String {
    let given = move || async move { Json(json!({"given": [{"id": grant}]})) };
    let routes = Router::new().route("/api/grants", get(given));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, routes).await });
    address
}
