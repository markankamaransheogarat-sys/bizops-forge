use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Supported industry archetypes with specific operational benchmarks.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum IndustryKind {
    Ecommerce,
    B2bAgency,
    Saas,
    LocalService,
    Manufacturing,
    #[default]
    Custom,
}

impl IndustryKind {
    pub fn label_ru(&self) -> &'static str {
        match self {
            Self::Ecommerce => "E-commerce / Товарный бизнес",
            Self::B2bAgency => "B2B-агентство / Услуги",
            Self::Saas => "SaaS / IT-продукт",
            Self::LocalService => "Локальный сервис / Клиника",
            Self::Manufacturing => "Производство / Сборка",
            Self::Custom => "Другая ниша",
        }
    }

    pub fn benchmark_net_margin(&self) -> f64 {
        match self {
            Self::Ecommerce => 18.0,
            Self::B2bAgency => 28.0,
            Self::Saas => 32.0,
            Self::LocalService => 22.0,
            Self::Manufacturing => 16.0,
            Self::Custom => 20.0,
        }
    }

    pub fn benchmark_payroll_ratio(&self) -> f64 {
        match self {
            Self::Ecommerce => 18.0,
            Self::B2bAgency => 45.0,
            Self::Saas => 40.0,
            Self::LocalService => 35.0,
            Self::Manufacturing => 28.0,
            Self::Custom => 32.0,
        }
    }
}

/// Single step in the business operational pipeline.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProcessStep {
    pub id: String,
    pub order: usize,
    pub name: String,
    pub owner_role: String,
    /// Active touch time per unit/deal in minutes.
    pub duration_minutes: f64,
    /// Queue / waiting / idle delay before this step starts (minutes).
    pub wait_minutes: f64,
    /// How many times this step runs per month.
    pub volume_per_month: f64,
    /// Stage pass-through / conversion percentage (0-100).
    pub conversion_pct: f64,
    /// Percentage of items sent back for rework/errors (0-100).
    pub rework_pct: f64,
    pub is_manual: bool,
    pub monthly_cost: f64,
    #[serde(default)]
    pub approval_layers: u8,
    #[serde(default)]
    pub tool: String,
}

/// Acquisition / sales channel economics.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ChannelMetric {
    pub name: String,
    pub monthly_spend: f64,
    pub leads: u32,
    pub deals: u32,
    pub revenue: f64,
    pub cogs_and_ops_cost: f64,
}

/// Team role & utilization data.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TeamRole {
    pub title: String,
    pub headcount: u32,
    pub monthly_salary_total: f64,
    /// Effective utilization percentage on value-adding work (0-100).
    pub utilization_pct: f64,
    #[serde(default)]
    pub overlaps_with: String,
}

/// Complete business operational snapshot uploaded by the user.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BusinessProfile {
    pub name: String,
    pub industry: IndustryKind,
    #[serde(default = "default_currency")]
    pub currency: String,
    pub monthly_revenue: f64,
    pub monthly_expenses: f64,
    pub payroll: f64,
    pub leads_per_month: u32,
    pub avg_ticket: f64,
    pub gross_margin_pct: f64,
    pub owner_hours_per_week: f64,
    pub team_size: u32,
    #[serde(default)]
    pub pain_points: Vec<String>,
    #[serde(default)]
    pub tools_used: Vec<String>,
    #[serde(default)]
    pub steps: Vec<ProcessStep>,
    #[serde(default)]
    pub channels: Vec<ChannelMetric>,
    #[serde(default)]
    pub roles: Vec<TeamRole>,
    #[serde(default)]
    pub notes: String,
}

fn default_currency() -> String {
    "₽".to_string()
}

/// Theory of Constraints bottleneck diagnosis.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BottleneckAnalysis {
    pub step_id: String,
    pub step_name: String,
    pub severity_score: f64,
    pub lead_time_share_pct: f64,
    pub monthly_revenue_at_risk: f64,
    pub rework_cost_monthly: f64,
    pub root_causes: Vec<String>,
    pub unlock_prescription: String,
}

/// Concrete item to cut, stop, or simplify immediately ("Что убрать").
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EliminationItem {
    pub id: String,
    pub category: String,
    pub title: String,
    pub target: String,
    pub reason: String,
    pub monthly_savings: f64,
    pub hours_saved_weekly: f64,
    /// 1 = trivial to cut today, 10 = structural change
    pub effort_score: u8,
    /// 1-100 business impact score
    pub impact_score: u8,
    pub urgency: String,
}

/// Redesigned process step showing Before -> After transformation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedesignedStep {
    pub order: usize,
    pub name: String,
    pub owner_role: String,
    pub action: String, // "keep", "automate", "merge", "eliminate", "parallelize"
    pub before_minutes: f64,
    pub after_minutes: f64,
    pub automation_trigger: String,
    pub kpi: String,
}

/// Full Before / After operational comparison.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessRedesign {
    pub cycle_time_before_hours: f64,
    pub cycle_time_after_hours: f64,
    pub cycle_time_reduction_pct: f64,
    pub manual_steps_before: usize,
    pub manual_steps_after: usize,
    pub steps: Vec<RedesignedStep>,
    pub raci_summary: Vec<RaciRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaciRow {
    pub process_area: String,
    pub responsible: String,
    pub accountable: String,
    pub sla: String,
    pub primary_kpi: String,
}

/// Actionable execution task in the 14/30-day roadmap.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionTask {
    pub id: String,
    pub horizon: String, // "48h", "Week 1", "Week 2", "Week 3-4"
    pub title: String,
    pub owner: String,
    pub expected_monthly_gain: f64,
    pub hours_freed_weekly: f64,
    pub impact_score: u8,
    pub effort_score: u8,
    pub steps_to_execute: Vec<String>,
}

/// Computed unit economics and financial benchmarks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitEconomics {
    pub net_profit_monthly: f64,
    pub net_margin_pct: f64,
    pub benchmark_net_margin_pct: f64,
    pub payroll_to_revenue_pct: f64,
    pub benchmark_payroll_pct: f64,
    pub blended_cac: f64,
    pub revenue_per_employee: f64,
    pub owner_effective_hourly_rate: f64,
    pub unprofitable_channels: Vec<String>,
    pub channel_breakdown: Vec<ChannelAuditRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelAuditRow {
    pub name: String,
    pub spend: f64,
    pub revenue: f64,
    pub net_contribution: f64,
    pub roas: f64,
    pub cac: f64,
    pub conversion_pct: f64,
    pub verdict: String, // "SCALE", "FIX", "CUT"
}

/// Ready-to-deploy Standard Operating Procedure (SOP) generated for key roles.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SopDocument {
    pub title: String,
    pub role: String,
    pub trigger: String,
    pub sla: String,
    pub checklist: Vec<String>,
    pub forbidden_actions: Vec<String>,
}

/// Ready-to-implement automation blueprint (n8n / Make / CRM webhooks).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationBlueprint {
    pub name: String,
    pub trigger: String,
    pub pipeline: Vec<String>,
    pub stack_suggestion: String,
    pub hours_saved_monthly: f64,
    pub estimated_build_hours: f64,
}

/// Adaptive diagnostic question asked by the agent to fill blind spots.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticQuestion {
    pub id: String,
    pub topic: String,
    pub question: String,
    pub why_it_matters: String,
    pub quick_options: Vec<String>,
}

/// Optional LLM-synthesized strategic layer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmInsights {
    pub model_used: String,
    pub executive_verdict: String,
    pub non_obvious_cuts: Vec<String>,
    pub process_architecture_notes: String,
    pub custom_followup_questions: Vec<String>,
}

/// Complete audit report returned by the Rust engine (+ optional LLM).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditReport {
    pub generated_at: DateTime<Utc>,
    pub health_score: u8,
    pub grade: String,
    pub executive_summary: String,
    pub monthly_waste_found: f64,
    pub projected_monthly_savings: f64,
    pub projected_revenue_uplift: f64,
    pub annual_ebitda_uplift: f64,
    pub owner_hours_freed_weekly: f64,
    pub bottleneck: Option<BottleneckAnalysis>,
    pub eliminations: Vec<EliminationItem>,
    pub process_redesign: ProcessRedesign,
    pub action_plan: Vec<ActionTask>,
    pub unit_economics: UnitEconomics,
    pub sops: Vec<SopDocument>,
    pub automations: Vec<AutomationBlueprint>,
    pub diagnostic_questions: Vec<DiagnosticQuestion>,
    pub llm_enhanced: bool,
    pub llm_insights: Option<LlmInsights>,
}

/// Summary of an uploaded CSV file parsed by Rust.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CsvSummary {
    pub filename: String,
    pub uploaded_at: DateTime<Utc>,
    pub rows_parsed: usize,
    pub detected_kind: String,
    pub total_amount: f64,
    pub lost_or_rework_amount: f64,
    pub stage_stats: Vec<CsvStageStat>,
    pub channel_stats: Vec<CsvChannelStat>,
    pub key_findings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CsvStageStat {
    pub stage: String,
    pub count: usize,
    pub total_value: f64,
    pub avg_hours: f64,
    pub rework_rate_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CsvChannelStat {
    pub channel: String,
    pub count: usize,
    pub won_count: usize,
    pub revenue: f64,
    pub cost: f64,
}

/// Interactive Q&A turn for the diagnostic interviewer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QaTurn {
    pub timestamp: DateTime<Utc>,
    pub question: String,
    pub answer: String,
    pub agent_reaction: String,
    pub delta_savings_discovered: f64,
}

/// Persisted workspace combining a business profile, audit, CSV data, and execution state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub profile: BusinessProfile,
    pub audit: Option<AuditReport>,
    #[serde(default)]
    pub completed_task_ids: Vec<String>,
    #[serde(default)]
    pub qa_history: Vec<QaTurn>,
    #[serde(default)]
    pub csv_summary: Option<CsvSummary>,
}

/// Live What-If simulator parameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimulationInput {
    /// Percentage reduction in manual work via automation (0-90).
    pub automation_level_pct: f64,
    /// Percentage reduction in rework/error rate (0-90).
    pub rework_reduction_pct: f64,
    /// Percentage of unprofitable ad spend eliminated (0-100).
    pub cut_bad_channels_pct: f64,
    /// Percentage improvement in bottleneck conversion (0-50).
    pub bottleneck_conversion_lift_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimulationResult {
    pub current_net_profit: f64,
    pub simulated_net_profit: f64,
    pub monthly_profit_delta: f64,
    pub annual_ebitda_delta: f64,
    pub simulated_net_margin_pct: f64,
    pub owner_hours_per_week_after: f64,
    pub cycle_time_hours_after: f64,
    pub payback_weeks: f64,
}

/// Stored LLM provider configuration (API key never returned in plain text).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LlmConfig {
    pub provider_name: String,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub api_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicLlmConfig {
    pub provider_name: String,
    pub base_url: String,
    pub model: String,
    pub has_api_key: bool,
}

impl From<&LlmConfig> for PublicLlmConfig {
    fn from(cfg: &LlmConfig) -> Self {
        Self {
            provider_name: cfg.provider_name.clone(),
            base_url: cfg.base_url.clone(),
            model: cfg.model.clone(),
            has_api_key: !cfg.api_key.trim().is_empty(),
        }
    }
}

/// Lightweight workspace summary for sidebar listing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceSummary {
    pub id: String,
    pub name: String,
    pub industry: IndustryKind,
    pub monthly_revenue: f64,
    pub currency: String,
    pub health_score: Option<u8>,
    pub monthly_waste_found: Option<f64>,
    pub updated_at: DateTime<Utc>,
}

/// Request payloads.
#[derive(Debug, Deserialize)]
pub struct CreateWorkspaceRequest {
    pub preset_id: Option<String>,
    pub profile: Option<BusinessProfile>,
}

#[derive(Debug, Deserialize)]
pub struct CsvUploadRequest {
    pub filename: String,
    pub content: String,
    #[serde(default)]
    pub merge_into_profile: bool,
}

#[derive(Debug, Deserialize)]
pub struct QaAnswerRequest {
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateLlmConfigRequest {
    pub provider_name: String,
    pub base_url: String,
    pub model: String,
    /// Optional: if omitted or empty, keeps existing key unless clear_api_key is true.
    pub api_key: Option<String>,
    #[serde(default)]
    pub clear_api_key: bool,
}

pub type PresetMap = HashMap<String, BusinessProfile>;
