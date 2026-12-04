use crate::error::{AppError, AppResult};
use crate::models::{
    BusinessProfile, ChannelMetric, CsvChannelStat, CsvStageStat, CsvSummary, ProcessStep,
};
use chrono::Utc;
use std::collections::HashMap;

#[derive(Default)]
struct StageAccum {
    count: usize,
    total_value: f64,
    hours_sum: f64,
    rework_count: usize,
}

#[derive(Default)]
struct ChannelAccum {
    count: usize,
    won_count: usize,
    revenue: f64,
    cost: f64,
}

/// Parses CRM/operations/financial CSV exports with bilingual header auto-detection.
pub fn analyze_csv(filename: &str, content: &str) -> AppResult<CsvSummary> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("CSV file is empty".to_string()));
    }

    // Detect delimiter (comma vs semicolon common in Russian Excel exports).
    let first_line = trimmed.lines().next().unwrap_or("");
    let delimiter = if first_line.matches(';').count() > first_line.matches(',').count() {
        b';'
    } else {
        b','
    };

    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(trimmed.as_bytes());

    let headers: Vec<String> = reader
        .headers()?
        .iter()
        .map(|h| h.trim().to_lowercase())
        .collect();

    if headers.is_empty() {
        return Err(AppError::Validation("CSV has no header row".to_string()));
    }

    let idx_stage = find_col(&headers, &["stage", "этап", "шаг", "step", "process"]);
    let idx_channel = find_col(
        &headers,
        &["channel", "source", "источник", "канал", "utm_source"],
    );
    let idx_amount = find_col(
        &headers,
        &[
            "amount",
            "revenue",
            "sum",
            "value",
            "чек",
            "сумма",
            "выручка",
        ],
    );
    let idx_cost = find_col(&headers, &["cost", "spend", "expense", "расход", "затраты"]);
    let idx_hours = find_col(
        &headers,
        &[
            "hours",
            "duration",
            "cycle_hours",
            "время",
            "часы",
            "длительность",
        ],
    );
    let idx_status = find_col(&headers, &["status", "статус", "outcome", "результат"]);
    let idx_rework = find_col(
        &headers,
        &["rework", "error", "возврат", "доработка", "брак"],
    );

    let mut rows_parsed = 0usize;
    let mut total_amount = 0.0f64;
    let mut lost_or_rework_amount = 0.0f64;
    let mut stages: HashMap<String, StageAccum> = HashMap::new();
    let mut channels: HashMap<String, ChannelAccum> = HashMap::new();

    for record_res in reader.records() {
        let record = record_res?;
        rows_parsed += 1;

        let stage = get_str(&record, idx_stage).unwrap_or_else(|| "General Flow".to_string());
        let channel =
            get_str(&record, idx_channel).unwrap_or_else(|| "Direct / Unknown".to_string());
        let amount = get_num(&record, idx_amount);
        let cost = get_num(&record, idx_cost);
        let hours = get_num(&record, idx_hours);
        let status_raw = get_str(&record, idx_status)
            .unwrap_or_default()
            .to_lowercase();
        let rework_raw = get_str(&record, idx_rework)
            .unwrap_or_default()
            .to_lowercase();

        let is_lost = matches_any(
            &status_raw,
            &[
                "lost",
                "fail",
                "cancel",
                "отказ",
                "проигрыш",
                "слив",
                "потер",
            ],
        );
        let is_won = matches_any(
            &status_raw,
            &["won", "paid", "closed", "done", "успех", "оплач", "закрыт"],
        );
        let is_rework = is_yes(&rework_raw)
            || matches_any(&status_raw, &["rework", "return", "доработка", "возврат"]);

        total_amount += amount;
        if is_lost || is_rework {
            lost_or_rework_amount += amount.max(cost);
        }

        let st = stages.entry(stage).or_default();
        st.count += 1;
        st.total_value += amount;
        st.hours_sum += hours;
        if is_rework || is_lost {
            st.rework_count += 1;
        }

        let ch = channels.entry(channel).or_default();
        ch.count += 1;
        if is_won || (!is_lost && amount > 0.0) {
            ch.won_count += 1;
            ch.revenue += amount;
        }
        ch.cost += cost;
    }

    if rows_parsed == 0 {
        return Err(AppError::Validation("CSV contains 0 data rows".to_string()));
    }

    let mut stage_stats: Vec<CsvStageStat> = stages
        .into_iter()
        .map(|(stage, acc)| CsvStageStat {
            stage,
            count: acc.count,
            total_value: round2(acc.total_value),
            avg_hours: if acc.count > 0 {
                round2(acc.hours_sum / acc.count as f64)
            } else {
                0.0
            },
            rework_rate_pct: if acc.count > 0 {
                round2((acc.rework_count as f64 / acc.count as f64) * 100.0)
            } else {
                0.0
            },
        })
        .collect();
    stage_stats.sort_by(|a, b| b.avg_hours.total_cmp(&a.avg_hours));

    let mut channel_stats: Vec<CsvChannelStat> = channels
        .into_iter()
        .map(|(channel, acc)| CsvChannelStat {
            channel,
            count: acc.count,
            won_count: acc.won_count,
            revenue: round2(acc.revenue),
            cost: round2(acc.cost),
        })
        .collect();
    channel_stats.sort_by(|a, b| b.revenue.total_cmp(&a.revenue));

    let mut key_findings = Vec::new();
    if let Some(slowest) = stage_stats.first() {
        key_findings.push(format!(
            "Самый долгий этап по CSV: «{}» — среднее время {:.1} ч, потери/возвраты {:.1}% ({} записей).",
            slowest.stage, slowest.avg_hours, slowest.rework_rate_pct, slowest.count
        ));
    }
    for ch in &channel_stats {
        if ch.cost > ch.revenue && ch.cost > 0.0 {
            key_findings.push(format!(
                "Убыточный канал в CSV: «{}» — расход {:.0}, выручка {:.0} (отрицательный ROI).",
                ch.channel, ch.cost, ch.revenue
            ));
        }
    }
    if lost_or_rework_amount > 0.0 {
        key_findings.push(format!(
            "Прямые потери / замороженная выручка на проигрышах и доработках: {:.0}.",
            lost_or_rework_amount
        ));
    }

    let detected_kind = if idx_stage.is_some() {
        "CRM / Process Log".to_string()
    } else if idx_channel.is_some() {
        "Marketing / Channel Attribution".to_string()
    } else {
        "Operational Ledger".to_string()
    };

    Ok(CsvSummary {
        filename: filename.to_string(),
        uploaded_at: Utc::now(),
        rows_parsed,
        detected_kind,
        total_amount: round2(total_amount),
        lost_or_rework_amount: round2(lost_or_rework_amount),
        stage_stats,
        channel_stats,
        key_findings,
    })
}

/// Merges parsed CSV metrics into an existing BusinessProfile so the audit engine reflects real data.
pub fn merge_csv_into_profile(profile: &mut BusinessProfile, summary: &CsvSummary) {
    if summary.total_amount > 0.0 && profile.monthly_revenue <= 0.0 {
        profile.monthly_revenue = summary.total_amount;
    }

    if !summary.stage_stats.is_empty() {
        let mut steps = Vec::new();
        for (i, st) in summary.stage_stats.iter().enumerate() {
            let active_min = (st.avg_hours * 60.0 * 0.35).max(10.0);
            let wait_min = (st.avg_hours * 60.0 * 0.65).max(0.0);
            steps.push(ProcessStep {
                id: format!("csv-step-{}", i + 1),
                order: i + 1,
                name: st.stage.clone(),
                owner_role: "Операционный специалист".to_string(),
                duration_minutes: round2(active_min),
                wait_minutes: round2(wait_min),
                volume_per_month: st.count as f64,
                conversion_pct: (100.0 - st.rework_rate_pct * 0.8).clamp(25.0, 99.0),
                rework_pct: st.rework_rate_pct,
                is_manual: st.avg_hours >= 1.5 || st.rework_rate_pct >= 10.0,
                monthly_cost: (st.count as f64 * st.avg_hours * 450.0).round(),
                approval_layers: if st.avg_hours >= 6.0 { 2 } else { 1 },
                tool: "Imported from CSV".to_string(),
            });
        }
        profile.steps = steps;
    }

    if !summary.channel_stats.is_empty() {
        let valid_channels: Vec<ChannelMetric> = summary
            .channel_stats
            .iter()
            .filter(|c| c.channel != "Direct / Unknown" || summary.channel_stats.len() == 1)
            .map(|c| ChannelMetric {
                name: c.channel.clone(),
                monthly_spend: c.cost,
                leads: c.count as u32,
                deals: c.won_count as u32,
                revenue: c.revenue,
                cogs_and_ops_cost: (c.revenue
                    * (1.0 - (profile.gross_margin_pct.clamp(10.0, 90.0) / 100.0)))
                    .round(),
            })
            .collect();
        if !valid_channels.is_empty() {
            profile.channels = valid_channels;
        }
    }
}

fn find_col(headers: &[String], candidates: &[&str]) -> Option<usize> {
    candidates
        .iter()
        .find_map(|cand| headers.iter().position(|h| h == cand || h.contains(cand)))
}

fn get_str(record: &csv::StringRecord, idx: Option<usize>) -> Option<String> {
    idx.and_then(|i| record.get(i))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn get_num(record: &csv::StringRecord, idx: Option<usize>) -> f64 {
    let Some(raw) = get_str(record, idx) else {
        return 0.0;
    };
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',' || *c == '-')
        .collect::<String>()
        .replace(',', ".");
    cleaned.parse::<f64>().unwrap_or(0.0)
}

fn matches_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

fn is_yes(val: &str) -> bool {
    matches!(val, "1" | "true" | "yes" | "да" | "y")
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bilingual_semicolon_crm_csv() {
        let csv_data = "Этап;Источник;Сумма;Расход;Время;Статус;Доработка\n\
                        Расчет КП;Telegram Ads;120000;45000;18;lost;да\n\
                        Расчет КП;Яндекс Директ;240000;30000;12;won;нет\n\
                        Согласование договора;Яндекс Директ;240000;0;26;won;да\n";

        let summary = analyze_csv("crm_export.csv", csv_data).expect("parse csv");
        assert_eq!(summary.rows_parsed, 3);
        assert_eq!(summary.detected_kind, "CRM / Process Log");
        assert!(summary.stage_stats.len() >= 2);
        assert!(summary.lost_or_rework_amount > 0.0);
        assert!(!summary.key_findings.is_empty());
    }
}
