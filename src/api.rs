use crate::csv_analyzer::{analyze_csv, merge_csv_into_profile};
use crate::engine::{render_markdown_report, run_deterministic_audit, simulate_what_if};
use crate::error::{AppError, AppResult};
use crate::llm::enrich_audit_with_llm;
use crate::models::{
    BusinessProfile, CreateWorkspaceRequest, CsvUploadRequest, LlmConfig, PublicLlmConfig,
    QaAnswerRequest, QaTurn, SimulationInput, UpdateLlmConfigRequest, Workspace,
};
use crate::presets::{default_presets, sample_crm_csv};
use crate::storage::Store;
use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse},
    routing::{get, post, put},
    Json, Router,
};
use chrono::Utc;
use serde::Serialize;
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing::warn;

const INDEX_HTML: &str = include_str!("../assets/index.html");
const STYLES_CSS: &str = include_str!("../assets/styles.css");
const APP_JS: &str = include_str!("../assets/app.js");

pub type AppState = Arc<Store>;

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    version: &'static str,
    engine: &'static str,
    workspaces_count: usize,
}

#[derive(Serialize)]
struct PresetSummary {
    id: String,
    name: String,
    industry_label: String,
    monthly_revenue: f64,
    currency: String,
}

pub fn build_router(store: AppState) -> Router {
    Router::new()
        .route("/", get(serve_index))
        .route("/assets/styles.css", get(serve_css))
        .route("/assets/app.js", get(serve_js))
        .route("/api/health", get(health))
        .route("/api/presets", get(list_presets))
        .route("/api/samples/crm.csv", get(download_sample_csv))
        .route(
            "/api/workspaces",
            get(list_workspaces).post(create_workspace),
        )
        .route(
            "/api/workspaces/:id",
            get(get_workspace)
                .put(update_workspace)
                .delete(delete_workspace),
        )
        .route("/api/workspaces/:id/audit", post(run_audit))
        .route("/api/workspaces/:id/simulate", post(simulate_workspace))
        .route("/api/workspaces/:id/csv", post(upload_csv))
        .route("/api/workspaces/:id/qa", post(answer_qa))
        .route(
            "/api/workspaces/:id/tasks/:task_id/toggle",
            post(toggle_task),
        )
        .route("/api/workspaces/:id/export", get(export_markdown))
        .route(
            "/api/settings/llm",
            get(get_llm_settings).put(update_llm_settings),
        )
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(store)
}

async fn serve_index() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn serve_css() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        STYLES_CSS,
    )
}

async fn serve_js() -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        APP_JS,
    )
}

async fn health(State(store): State<AppState>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        engine: "bizops-forge-rust",
        workspaces_count: store.workspace_count().await,
    })
}

async fn list_presets() -> Json<Vec<PresetSummary>> {
    let presets = default_presets();
    let mut list: Vec<PresetSummary> = presets
        .into_iter()
        .map(|(id, p)| PresetSummary {
            id,
            name: p.name,
            industry_label: p.industry.label_ru().to_string(),
            monthly_revenue: p.monthly_revenue,
            currency: p.currency,
        })
        .collect();
    list.sort_by(|a, b| a.id.cmp(&b.id));
    Json(list)
}

async fn download_sample_csv() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"sample_crm_export.csv\"",
            ),
        ],
        sample_crm_csv(),
    )
}

async fn list_workspaces(
    State(store): State<AppState>,
) -> Json<Vec<crate::models::WorkspaceSummary>> {
    Json(store.list_workspaces().await)
}

async fn create_workspace(
    State(store): State<AppState>,
    Json(req): Json<CreateWorkspaceRequest>,
) -> AppResult<(StatusCode, Json<Workspace>)> {
    let profile = if let Some(preset_id) = req.preset_id {
        let presets = default_presets();
        presets
            .get(&preset_id)
            .cloned()
            .ok_or_else(|| AppError::Validation(format!("Unknown preset: {}", preset_id)))?
    } else if let Some(p) = req.profile {
        if p.name.trim().is_empty() {
            return Err(AppError::Validation("Business name cannot be empty".into()));
        }
        p
    } else {
        return Err(AppError::Validation(
            "Provide either preset_id or profile".into(),
        ));
    };

    let now = Utc::now();
    let audit = run_deterministic_audit(&profile, None);
    let ws = Workspace {
        id: uuid::Uuid::new_v4().to_string(),
        created_at: now,
        updated_at: now,
        profile,
        audit: Some(audit),
        completed_task_ids: vec![],
        qa_history: vec![],
        csv_summary: None,
    };

    let saved = store.upsert_workspace(ws).await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

async fn get_workspace(
    State(store): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Workspace>> {
    Ok(Json(store.get_workspace(&id).await?))
}

async fn update_workspace(
    State(store): State<AppState>,
    Path(id): Path<String>,
    Json(profile): Json<BusinessProfile>,
) -> AppResult<Json<Workspace>> {
    if profile.name.trim().is_empty() {
        return Err(AppError::Validation("Business name cannot be empty".into()));
    }
    let mut ws = store.get_workspace(&id).await?;
    ws.profile = profile;
    ws.updated_at = Utc::now();
    ws.audit = Some(run_deterministic_audit(&ws.profile, None));
    let saved = store.upsert_workspace(ws).await?;
    Ok(Json(saved))
}

async fn delete_workspace(
    State(store): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    store.delete_workspace(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn run_audit(
    State(store): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Workspace>> {
    let mut ws = store.get_workspace(&id).await?;
    let base = run_deterministic_audit(&ws.profile, None);

    let llm_cfg = store.get_llm_config().await;
    let final_audit = if !llm_cfg.api_key.trim().is_empty() {
        match enrich_audit_with_llm(&llm_cfg, &ws.profile, &base).await {
            Ok(insights) => run_deterministic_audit(&ws.profile, Some(insights)),
            Err(err) => {
                warn!(
                    "LLM enrichment failed, falling back to deterministic audit: {}",
                    err
                );
                base
            }
        }
    } else {
        base
    };

    ws.audit = Some(final_audit);
    ws.updated_at = Utc::now();
    let saved = store.upsert_workspace(ws).await?;
    Ok(Json(saved))
}

async fn simulate_workspace(
    State(store): State<AppState>,
    Path(id): Path<String>,
    Json(input): Json<SimulationInput>,
) -> AppResult<Json<crate::models::SimulationResult>> {
    let ws = store.get_workspace(&id).await?;
    Ok(Json(simulate_what_if(&ws.profile, &input)))
}

async fn upload_csv(
    State(store): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<CsvUploadRequest>,
) -> AppResult<Json<Workspace>> {
    let mut ws = store.get_workspace(&id).await?;
    let summary = analyze_csv(&req.filename, &req.content)?;
    if req.merge_into_profile {
        merge_csv_into_profile(&mut ws.profile, &summary);
    }
    ws.csv_summary = Some(summary);
    ws.audit = Some(run_deterministic_audit(&ws.profile, None));
    ws.updated_at = Utc::now();
    let saved = store.upsert_workspace(ws).await?;
    Ok(Json(saved))
}

async fn answer_qa(
    State(store): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<QaAnswerRequest>,
) -> AppResult<Json<Workspace>> {
    let answer = req.answer.trim();
    if answer.is_empty() {
        return Err(AppError::Validation("Answer cannot be empty".into()));
    }

    let mut ws = store.get_workspace(&id).await?;
    let prev_waste = ws
        .audit
        .as_ref()
        .map(|a| a.monthly_waste_found)
        .unwrap_or(0.0);

    // Apply structured heuristics from diagnostic answer into the profile.
    let lower = answer.to_lowercase();
    let mut reaction_parts = Vec::new();

    if lower.contains("кп")
        || lower.contains("согласов")
        || lower.contains("таблиц")
        || lower.contains("ручн")
    {
        ws.profile
            .pain_points
            .push(format!("Подтверждено интервью: {}", answer));
        if let Some(step) = ws
            .profile
            .steps
            .iter_mut()
            .max_by(|a, b| a.wait_minutes.total_cmp(&b.wait_minutes))
        {
            step.is_manual = true;
            step.approval_layers = step.approval_layers.max(2);
            reaction_parts.push(format!(
                "Зафиксирован ручной барьер на этапе «{}» — повышен приоритет автоматизации.",
                step.name
            ));
        }
    }

    if lower.contains("повторных покупок") && (lower.contains("нет") || lower.contains("резать"))
    {
        reaction_parts.push("Подтверждено отсутствие LTV-возврата: убыточные каналы помечены к немедленному отключению.".to_string());
    }

    if lower.contains("ltv") || lower.contains("2–3 мес") || lower.contains("2-3 мес") {
        reaction_parts.push("Учтён отложенный LTV: рекомендуется не отключать канал полностью, а перевести на когортный Stop-Loss контроль.".to_string());
    }

    if reaction_parts.is_empty() {
        ws.profile.notes = format!(
            "{}\n[Интервью]: {} -> {}",
            ws.profile.notes, req.question, answer
        )
        .trim()
        .to_string();
        reaction_parts.push(
            "Ответ добавлен в операционную модель, рекомендации и приоритеты пересчитаны."
                .to_string(),
        );
    }

    let new_audit = run_deterministic_audit(&ws.profile, None);
    let delta = (new_audit.monthly_waste_found - prev_waste).max(0.0);
    ws.audit = Some(new_audit);
    ws.qa_history.push(QaTurn {
        timestamp: Utc::now(),
        question: req.question,
        answer: answer.to_string(),
        agent_reaction: reaction_parts.join(" "),
        delta_savings_discovered: delta,
    });
    ws.updated_at = Utc::now();

    let saved = store.upsert_workspace(ws).await?;
    Ok(Json(saved))
}

async fn toggle_task(
    State(store): State<AppState>,
    Path((id, task_id)): Path<(String, String)>,
) -> AppResult<Json<Workspace>> {
    let mut ws = store.get_workspace(&id).await?;
    if let Some(pos) = ws.completed_task_ids.iter().position(|t| t == &task_id) {
        ws.completed_task_ids.remove(pos);
    } else {
        ws.completed_task_ids.push(task_id);
    }
    ws.updated_at = Utc::now();
    let saved = store.upsert_workspace(ws).await?;
    Ok(Json(saved))
}

async fn export_markdown(
    State(store): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let ws = store.get_workspace(&id).await?;
    let md = render_markdown_report(&ws);
    Ok((
        [
            (header::CONTENT_TYPE, "text/markdown; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"bizops_audit_report.md\"",
            ),
        ],
        md,
    ))
}

async fn get_llm_settings(State(store): State<AppState>) -> Json<PublicLlmConfig> {
    let cfg = store.get_llm_config().await;
    Json(PublicLlmConfig::from(&cfg))
}

async fn update_llm_settings(
    State(store): State<AppState>,
    Json(req): Json<UpdateLlmConfigRequest>,
) -> AppResult<Json<PublicLlmConfig>> {
    let mut existing = store.get_llm_config().await;
    existing.provider_name = req.provider_name;
    existing.base_url = req.base_url;
    existing.model = req.model;
    if req.clear_api_key {
        existing.api_key.clear();
    } else if let Some(key) = req.api_key {
        if !key.trim().is_empty() {
            existing.api_key = key.trim().to_string();
        }
    }
    store.set_llm_config(existing.clone()).await?;
    Ok(Json(PublicLlmConfig::from(&existing)))
}
