use crate::error::{AppError, AppResult};
use crate::models::{AuditReport, BusinessProfile, LlmConfig, LlmInsights};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    temperature: f32,
    messages: Vec<ChatMessage<'a>>,
}

#[derive(Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatMessageResp,
}

#[derive(Deserialize)]
struct ChatMessageResp {
    content: String,
}

#[derive(Deserialize)]
struct ParsedInsights {
    #[serde(default)]
    executive_verdict: String,
    #[serde(default)]
    non_obvious_cuts: Vec<String>,
    #[serde(default)]
    process_architecture_notes: String,
    #[serde(default)]
    custom_followup_questions: Vec<String>,
}

/// Calls an OpenAI-compatible chat completions endpoint to enrich the deterministic audit.
pub async fn enrich_audit_with_llm(
    cfg: &LlmConfig,
    profile: &BusinessProfile,
    base_report: &AuditReport,
) -> AppResult<LlmInsights> {
    if cfg.api_key.trim().is_empty() {
        return Err(AppError::Llm("LLM API key is not configured".to_string()));
    }

    let endpoint = format!("{}/chat/completions", cfg.base_url.trim_end_matches('/'));
    let bottleneck_txt = base_report
        .bottleneck
        .as_ref()
        .map(|b| {
            format!(
                "{} (severity {}, revenue at risk {})",
                b.step_name, b.severity_score, b.monthly_revenue_at_risk
            )
        })
        .unwrap_or_else(|| "не выявлено".to_string());

    let user_prompt = format!(
        "Проанализируй бизнес и верни СТРОГО JSON без лишнего текста.\n\
         Бизнес: {} ({}), выручка {}{:.0}/мес, расходы {}{:.0}/мес, ФОТ {}{:.0}/мес, команда {} чел., время собственника {:.0} ч/нед.\n\
         Боли: {}\n\
         Инструменты: {}\n\
         Главное узкое горлышко (расчёт движка): {}\n\
         Найденные потери: {}{:.0}/мес.\n\
         Убыточные каналы: {:?}\n\
         Верни JSON со схемой:\n\
         {{\"executive_verdict\": \"жёсткий конкретный вердикт на русском (3-4 предложения)\", \
           \"non_obvious_cuts\": [\"3-5 конкретных неочевидных вещей, которые нужно убрать или перестроить\"], \
           \"process_architecture_notes\": \"как конкретно перестроить конвейер процессов и роли под ключ\", \
           \"custom_followup_questions\": [\"2-3 острых уточняющих вопроса собственнику\"]}}",
        profile.name,
        profile.industry.label_ru(),
        profile.currency,
        profile.monthly_revenue,
        profile.currency,
        profile.monthly_expenses,
        profile.currency,
        profile.payroll,
        profile.team_size,
        profile.owner_hours_per_week,
        profile.pain_points.join("; "),
        profile.tools_used.join(", "),
        bottleneck_txt,
        profile.currency,
        base_report.monthly_waste_found,
        base_report.unit_economics.unprofitable_channels,
    );

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(35))
        .build()
        .map_err(|e| AppError::Llm(e.to_string()))?;

    let req_body = ChatRequest {
        model: &cfg.model,
        temperature: 0.25,
        messages: vec![
            ChatMessage {
                role: "system",
                content: "Ты — жёсткий, конкретный операционный директор (COO) и аудитор бизнес-процессов. Без воды. Отвечай валидным JSON.",
            },
            ChatMessage {
                role: "user",
                content: &user_prompt,
            },
        ],
    };

    let resp = client
        .post(&endpoint)
        .bearer_auth(cfg.api_key.trim())
        .json(&req_body)
        .send()
        .await
        .map_err(|e| AppError::Llm(e.to_string()))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(AppError::Llm(format!("HTTP {}: {}", status, text)));
    }

    let parsed: ChatResponse = resp
        .json()
        .await
        .map_err(|e| AppError::Llm(e.to_string()))?;

    let content = parsed
        .choices
        .into_iter()
        .next()
        .map(|c| c.message.content)
        .unwrap_or_default();

    let clean_json = extract_json_block(&content);
    let insights: ParsedInsights = serde_json::from_str(clean_json).unwrap_or(ParsedInsights {
        executive_verdict: content.chars().take(600).collect(),
        non_obvious_cuts: vec![],
        process_architecture_notes: String::new(),
        custom_followup_questions: vec![],
    });

    Ok(LlmInsights {
        model_used: cfg.model.clone(),
        executive_verdict: insights.executive_verdict,
        non_obvious_cuts: insights.non_obvious_cuts,
        process_architecture_notes: insights.process_architecture_notes,
        custom_followup_questions: insights.custom_followup_questions,
    })
}

fn extract_json_block(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(start) = trimmed.find('{') {
        if let Some(end) = trimmed.rfind('}') {
            if end >= start {
                return &trimmed[start..=end];
            }
        }
    }
    trimmed
}
