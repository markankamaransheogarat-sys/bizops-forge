mod api;
mod csv_analyzer;
mod engine;
mod error;
mod llm;
mod models;
mod presets;
mod storage;

use crate::engine::run_deterministic_audit;
use crate::models::Workspace;
use crate::presets::default_presets;
use crate::storage::Store;
use chrono::Utc;
use std::net::SocketAddr;
use std::sync::Arc;
use tracing::info;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let data_dir = std::env::var("BIZOPS_DATA_DIR").unwrap_or_else(|_| "./data".to_string());
    let store = Arc::new(Store::open(&data_dir).await?);

    // Seed initial workspaces on first launch so the dashboard opens with live audits ready.
    if store.workspace_count().await == 0 {
        let presets = default_presets();
        for key in ["b2b_agency", "ecommerce"] {
            if let Some(profile) = presets.get(key) {
                let now = Utc::now();
                let audit = run_deterministic_audit(profile, None);
                let ws = Workspace {
                    id: uuid::Uuid::new_v4().to_string(),
                    created_at: now,
                    updated_at: now,
                    profile: profile.clone(),
                    audit: Some(audit),
                    completed_task_ids: vec![],
                    qa_history: vec![],
                    csv_summary: None,
                };
                store.upsert_workspace(ws).await?;
            }
        }
        info!("Seeded initial demo workspaces into {}", data_dir);
    }

    let host = std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8088);
    let addr: SocketAddr = format!("{}:{}", host, port).parse()?;

    let app = api::build_router(store);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    info!("BizOps Forge Dashboard listening on http://{}", addr);

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    info!("Shutdown signal received, stopping server gracefully.");
}
