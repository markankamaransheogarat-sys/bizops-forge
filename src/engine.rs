use crate::models::{
    ActionTask, AuditReport, AutomationBlueprint, BottleneckAnalysis, BusinessProfile,
    ChannelAuditRow, DiagnosticQuestion, EliminationItem, LlmInsights, ProcessRedesign,
    ProcessStep, RaciRow, RedesignedStep, SimulationInput, SimulationResult, SopDocument,
    UnitEconomics, Workspace,
};
use chrono::Utc;
use std::fmt::Write as _;

/// Runs the deterministic quantitative, Lean, and Theory-of-Constraints audit engine.
pub fn run_deterministic_audit(
    profile: &BusinessProfile,
    llm_insights: Option<LlmInsights>,
) -> AuditReport {
    let unit_economics = compute_unit_economics(profile);
    let bottleneck = detect_bottleneck(profile);
    let mut eliminations = detect_eliminations(profile, &unit_economics);
    eliminations.sort_by(|a, b| {
        b.monthly_savings
            .total_cmp(&a.monthly_savings)
            .then_with(|| b.impact_score.cmp(&a.impact_score))
    });

    let process_redesign = build_process_redesign(profile, bottleneck.as_ref());
    let action_plan = build_action_plan(&eliminations, bottleneck.as_ref(), &process_redesign);
    let sops = generate_sops(profile, bottleneck.as_ref());
    let automations = generate_automations(profile, &process_redesign);
    let diagnostic_questions =
        generate_diagnostic_questions(profile, &unit_economics, bottleneck.as_ref());

    let monthly_waste_found: f64 = eliminations.iter().map(|e| e.monthly_savings).sum();
    let projected_monthly_savings = round2(monthly_waste_found * 0.78);
    let projected_revenue_uplift = bottleneck
        .as_ref()
        .map(|b| round2(b.monthly_revenue_at_risk * 0.45))
        .unwrap_or(0.0);
    let annual_ebitda_uplift =
        round2((projected_monthly_savings + projected_revenue_uplift) * 12.0);
    let owner_hours_freed_weekly = round2(
        eliminations
            .iter()
            .map(|e| e.hours_saved_weekly)
            .sum::<f64>()
            .min(profile.owner_hours_per_week * 0.65 + 12.0),
    );

    let health_score = compute_health_score(
        profile,
        &unit_economics,
        bottleneck.as_ref(),
        monthly_waste_found,
    );
    let grade = match health_score {
        85..=100 => "A",
        70..=84 => "B",
        55..=69 => "C",
        40..=54 => "D",
        _ => "F",
    }
    .to_string();

    let bottleneck_phrase = bottleneck
        .as_ref()
        .map(|b| format!("Главное узкое горлышко — «{}».", b.step_name))
        .unwrap_or_else(|| {
            "Детальные этапы процесса не заданы — аудит выполнен по финансовой и ролевой модели."
                .to_string()
        });

    let executive_summary = format!(
        "Индекс операционного здоровья: {}/100 ({}). Найдено прямых потерь и неэффективных затрат на {}{:.0}/мес. {} Потенциал роста EBITDA: +{}{:.0}/год при высвобождении ~{:.1} ч/нед времени собственника.",
        health_score,
        grade,
        profile.currency,
        monthly_waste_found,
        bottleneck_phrase,
        profile.currency,
        annual_ebitda_uplift,
        owner_hours_freed_weekly,
    );

    AuditReport {
        generated_at: Utc::now(),
        health_score,
        grade,
        executive_summary,
        monthly_waste_found: round2(monthly_waste_found),
        projected_monthly_savings,
        projected_revenue_uplift,
        annual_ebitda_uplift,
        owner_hours_freed_weekly,
        bottleneck,
        eliminations,
        process_redesign,
        action_plan,
        unit_economics,
        sops,
        automations,
        diagnostic_questions,
        llm_enhanced: llm_insights.is_some(),
        llm_insights,
    }
}

/// Interactive What-If simulator recalculating net profit, margin, and owner load.
pub fn simulate_what_if(profile: &BusinessProfile, input: &SimulationInput) -> SimulationResult {
    let unit = compute_unit_economics(profile);
    let auto = input.automation_level_pct.clamp(0.0, 90.0) / 100.0;
    let rework_cut = input.rework_reduction_pct.clamp(0.0, 90.0) / 100.0;
    let bad_channel_cut = input.cut_bad_channels_pct.clamp(0.0, 100.0) / 100.0;
    let conv_lift = input.bottleneck_conversion_lift_pct.clamp(0.0, 50.0) / 100.0;

    let manual_cost_pool: f64 = profile
        .steps
        .iter()
        .filter(|s| s.is_manual)
        .map(|s| s.monthly_cost)
        .sum();
    let rework_cost_pool: f64 = profile
        .steps
        .iter()
        .map(|s| s.monthly_cost * (s.rework_pct / 100.0))
        .sum();
    let bad_channel_losses: f64 = unit
        .channel_breakdown
        .iter()
        .filter(|c| c.verdict == "CUT" && c.net_contribution < 0.0)
        .map(|c| -c.net_contribution)
        .sum();

    let savings_from_automation = manual_cost_pool * auto * 0.55;
    let savings_from_rework = rework_cost_pool * rework_cut * 0.85;
    let savings_from_channels = bad_channel_losses * bad_channel_cut;

    let gross_margin_ratio = (profile.gross_margin_pct.clamp(5.0, 95.0)) / 100.0;
    let revenue_gain = profile.monthly_revenue * conv_lift * 0.5;
    let gross_profit_gain = revenue_gain * gross_margin_ratio;

    let monthly_profit_delta = round2(
        savings_from_automation + savings_from_rework + savings_from_channels + gross_profit_gain,
    );
    let simulated_net_profit = round2(unit.net_profit_monthly + monthly_profit_delta);
    let simulated_revenue = (profile.monthly_revenue + revenue_gain).max(1.0);
    let simulated_net_margin_pct = round2((simulated_net_profit / simulated_revenue) * 100.0);

    let total_cycle_hours_before: f64 = profile
        .steps
        .iter()
        .map(|s| (s.duration_minutes + s.wait_minutes) / 60.0)
        .sum();
    let cycle_time_hours_after =
        round2(total_cycle_hours_before * (1.0 - auto * 0.48 - rework_cut * 0.15).max(0.25));

    let owner_hours_per_week_after = round2(
        (profile.owner_hours_per_week * (1.0 - auto * 0.38 - rework_cut * 0.12))
            .max(8.0)
            .min(profile.owner_hours_per_week),
    );

    let impl_cost_proxy = (manual_cost_pool * 0.35)
        .max(profile.monthly_revenue * 0.03)
        .max(15_000.0);
    let payback_weeks = if monthly_profit_delta > 1.0 {
        round2((impl_cost_proxy / monthly_profit_delta) * 4.33).max(0.5)
    } else {
        52.0
    };

    SimulationResult {
        current_net_profit: unit.net_profit_monthly,
        simulated_net_profit,
        monthly_profit_delta,
        annual_ebitda_delta: round2(monthly_profit_delta * 12.0),
        simulated_net_margin_pct,
        owner_hours_per_week_after,
        cycle_time_hours_after,
        payback_weeks,
    }
}

fn compute_unit_economics(profile: &BusinessProfile) -> UnitEconomics {
    let rev = profile.monthly_revenue.max(0.0);
    let exp = profile.monthly_expenses.max(0.0);
    let net_profit_monthly = round2(rev - exp);
    let net_margin_pct = if rev > 0.0 {
        round2((net_profit_monthly / rev) * 100.0)
    } else {
        0.0
    };

    let payroll_to_revenue_pct = if rev > 0.0 {
        round2((profile.payroll / rev) * 100.0)
    } else {
        0.0
    };

    let total_channel_spend: f64 = profile.channels.iter().map(|c| c.monthly_spend).sum();
    let total_channel_deals: u32 = profile.channels.iter().map(|c| c.deals).sum();
    let blended_cac = if total_channel_deals > 0 {
        round2(total_channel_spend / total_channel_deals as f64)
    } else if profile.leads_per_month > 0 {
        round2((exp * 0.15) / (profile.leads_per_month as f64 * 0.15).max(1.0))
    } else {
        0.0
    };

    let team = profile.team_size.max(1) as f64;
    let revenue_per_employee = round2(rev / team);

    let owner_monthly_hours = (profile.owner_hours_per_week * 4.33).max(1.0);
    let owner_effective_hourly_rate = round2(net_profit_monthly.max(0.0) / owner_monthly_hours);

    let mut unprofitable_channels = Vec::new();
    let mut channel_breakdown = Vec::new();

    for ch in &profile.channels {
        let net_contribution = round2(ch.revenue - ch.monthly_spend - ch.cogs_and_ops_cost);
        let roas = if ch.monthly_spend > 0.0 {
            round2(ch.revenue / ch.monthly_spend)
        } else {
            0.0
        };
        let cac = if ch.deals > 0 {
            round2(ch.monthly_spend / ch.deals as f64)
        } else {
            ch.monthly_spend
        };
        let conversion_pct = if ch.leads > 0 {
            round2((ch.deals as f64 / ch.leads as f64) * 100.0)
        } else {
            0.0
        };

        let verdict = if net_contribution < 0.0 || (ch.monthly_spend > 0.0 && roas < 1.8) {
            unprofitable_channels.push(ch.name.clone());
            "CUT"
        } else if roas >= 4.0 && conversion_pct >= 8.0 {
            "SCALE"
        } else {
            "FIX"
        }
        .to_string();

        channel_breakdown.push(ChannelAuditRow {
            name: ch.name.clone(),
            spend: round2(ch.monthly_spend),
            revenue: round2(ch.revenue),
            net_contribution,
            roas,
            cac,
            conversion_pct,
            verdict,
        });
    }

    UnitEconomics {
        net_profit_monthly,
        net_margin_pct,
        benchmark_net_margin_pct: profile.industry.benchmark_net_margin(),
        payroll_to_revenue_pct,
        benchmark_payroll_pct: profile.industry.benchmark_payroll_ratio(),
        blended_cac,
        revenue_per_employee,
        owner_effective_hourly_rate,
        unprofitable_channels,
        channel_breakdown,
    }
}

fn detect_bottleneck(profile: &BusinessProfile) -> Option<BottleneckAnalysis> {
    if profile.steps.is_empty() {
        return None;
    }

    let total_lead_time: f64 = profile
        .steps
        .iter()
        .map(|s| (s.duration_minutes + s.wait_minutes).max(1.0))
        .sum();

    let mut scored: Vec<(&ProcessStep, f64)> = profile
        .steps
        .iter()
        .map(|s| {
            let lead = (s.duration_minutes + s.wait_minutes).max(1.0);
            let wait_penalty = if s.wait_minutes > s.duration_minutes * 2.0 {
                1.35
            } else {
                1.0
            };
            let drop_factor = 1.0 + ((100.0 - s.conversion_pct.clamp(0.0, 100.0)) / 35.0);
            let rework_factor = 1.0 + (s.rework_pct.clamp(0.0, 100.0) / 25.0);
            let manual_factor = if s.is_manual { 1.25 } else { 0.85 };
            let approval_factor = 1.0 + (s.approval_layers as f64 * 0.2);

            let score = (lead / total_lead_time.max(1.0))
                * 100.0
                * wait_penalty
                * drop_factor
                * rework_factor
                * manual_factor
                * approval_factor;
            (s, score)
        })
        .collect();

    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (worst, raw_score) = scored[0];

    let lead_time_share_pct =
        round2(((worst.duration_minutes + worst.wait_minutes) / total_lead_time.max(1.0)) * 100.0);
    let drop_loss_ratio = (100.0 - worst.conversion_pct.clamp(0.0, 100.0)) / 100.0;
    let monthly_revenue_at_risk = round2(profile.monthly_revenue * drop_loss_ratio * 0.42);
    let rework_cost_monthly = round2(worst.monthly_cost * (worst.rework_pct / 100.0));

    let mut root_causes = Vec::new();
    if worst.wait_minutes > worst.duration_minutes {
        root_causes.push(format!(
            "Время простоя в очереди ({:.0} мин) превышает активную работу ({:.0} мин) — задачи лежат без SLA.",
            worst.wait_minutes, worst.duration_minutes
        ));
    }
    if worst.rework_pct >= 10.0 {
        root_causes.push(format!(
            "Высокий процент возвратов/брака ({:.1}%) создаёт двойную нагрузку на команду.",
            worst.rework_pct
        ));
    }
    if worst.approval_layers >= 2 {
        root_causes.push(format!(
            "Избыточная цепочка согласований ({} уровн.) искусственно тормозит поток.",
            worst.approval_layers
        ));
    }
    if worst.is_manual {
        root_causes.push(format!(
            "Ручное выполнение при объёме {:.0} операций/мес (инструмент: {}).",
            worst.volume_per_month,
            if worst.tool.is_empty() {
                "таблицы/чаты"
            } else {
                &worst.tool
            }
        ));
    }
    if root_causes.is_empty() {
        root_causes
            .push("Наибольшая доля времени цикла и падения конверсии в воронке.".to_string());
    }

    let unlock_prescription = if worst.is_manual && worst.wait_minutes > 60.0 {
        format!(
            "Ввести авто-триггер на входе этапа «{}» (шаблонизация + SLA {} мин) и убрать промежуточные согласования до лимита.",
            worst.name,
            (worst.duration_minutes * 1.5).max(15.0) as u32
        )
    } else if worst.rework_pct >= 10.0 {
        format!(
            "Поставить обязательный pre-flight чеклист перед этапом «{}» (DoR — Definition of Ready), чтобы остановить брак на входе.",
            worst.name
        )
    } else {
        format!(
            "Разгрузить роль «{}» на этапе «{}» через параллельное выполнение и авто-уведомления при превышении SLA.",
            worst.owner_role, worst.name
        )
    };

    Some(BottleneckAnalysis {
        step_id: worst.id.clone(),
        step_name: worst.name.clone(),
        severity_score: round2(raw_score.clamp(15.0, 99.0)),
        lead_time_share_pct,
        monthly_revenue_at_risk,
        rework_cost_monthly,
        root_causes,
        unlock_prescription,
    })
}

fn detect_eliminations(profile: &BusinessProfile, unit: &UnitEconomics) -> Vec<EliminationItem> {
    let mut items = Vec::new();
    let mut seq = 1usize;

    // 1. Unprofitable acquisition channels ("CUT")
    for ch in &unit.channel_breakdown {
        if ch.verdict == "CUT" {
            let loss = if ch.net_contribution < 0.0 {
                -ch.net_contribution
            } else {
                ch.spend * 0.6
            };
            items.push(EliminationItem {
                id: format!("elim-{}", seq),
                category: "Маркетинг / Каналы".to_string(),
                title: format!("Отключить или заморозить убыточный канал «{}»", ch.name),
                target: ch.name.clone(),
                reason: format!(
                    "ROAS {:.2}x, чистый вклад {:.0}{} при расходе {:.0}{}. Сжигает маржу.",
                    ch.roas, ch.net_contribution, profile.currency, ch.spend, profile.currency
                ),
                monthly_savings: round2(loss.max(ch.spend * 0.5)),
                hours_saved_weekly: 2.5,
                effort_score: 1,
                impact_score: 92,
                urgency: "Сегодня".to_string(),
            });
            seq += 1;
        }
    }

    // 2. Redundant approvals and manual high-frequency steps
    for step in &profile.steps {
        if step.approval_layers >= 2 {
            let monthly_wait_hours = (step.wait_minutes * step.volume_per_month) / 60.0;
            let savings = round2((step.monthly_cost * 0.22).max(monthly_wait_hours * 400.0));
            items.push(EliminationItem {
                id: format!("elim-{}", seq),
                category: "Бюрократия / Согласования".to_string(),
                title: format!("Убрать {}-уровневое согласование на этапе «{}»", step.approval_layers, step.name),
                target: step.name.clone(),
                reason: format!(
                    "Ожидание {:.0} мин на каждую из {:.0} операций/мес блокирует поток. Заменить на правило авто-одобрения по лимиту.",
                    step.wait_minutes, step.volume_per_month
                ),
                monthly_savings: savings,
                hours_saved_weekly: round2((monthly_wait_hours * 0.15).clamp(1.5, 14.0)),
                effort_score: 2,
                impact_score: 86,
                urgency: "48 часов".to_string(),
            });
            seq += 1;
        }

        if step.is_manual && (step.volume_per_month >= 30.0 || step.monthly_cost >= 25_000.0) {
            let monthly_hours = (step.duration_minutes * step.volume_per_month) / 60.0;
            let weekly_hours = round2((monthly_hours / 4.33) * 0.7);
            let savings = round2(step.monthly_cost * 0.55);
            items.push(EliminationItem {
                id: format!("elim-{}", seq),
                category: "Ручная рутина (Muda)".to_string(),
                title: format!("Автоматизировать ручной этап «{}»", step.name),
                target: format!("{} ({})", step.name, step.owner_role),
                reason: format!(
                    "Выполняется вручную {:.0} раз/мес по {:.0} мин (~{:.0} ч/мес). Высокий риск человеческой ошибки ({:.1}% возвратов).",
                    step.volume_per_month, step.duration_minutes, monthly_hours, step.rework_pct
                ),
                monthly_savings: savings,
                hours_saved_weekly: weekly_hours.max(2.0),
                effort_score: 4,
                impact_score: 88,
                urgency: "Неделя 1".to_string(),
            });
            seq += 1;
        }

        if step.rework_pct >= 12.0 {
            let rework_loss = round2(step.monthly_cost * (step.rework_pct / 100.0) * 1.4);
            items.push(EliminationItem {
                id: format!("elim-{}", seq),
                category: "Брак и переделки".to_string(),
                title: format!("Ликвидировать переделки ({:.0}%) на этапе «{}»", step.rework_pct, step.name),
                target: step.name.clone(),
                reason: "Каждая переделка съедает повторную загрузку команды и задерживает выдачу клиенту.".to_string(),
                monthly_savings: rework_loss.max(8_000.0),
                hours_saved_weekly: round2((step.rework_pct / 100.0) * 12.0).max(1.5),
                effort_score: 3,
                impact_score: 82,
                urgency: "Неделя 1".to_string(),
            });
            seq += 1;
        }
    }

    // 3. Role overlap & underutilization
    for role in &profile.roles {
        if role.utilization_pct < 65.0 || !role.overlaps_with.trim().is_empty() {
            let waste_ratio = ((78.0 - role.utilization_pct).max(12.0) / 100.0).min(0.45);
            let savings = round2(role.monthly_salary_total * waste_ratio);
            let overlap_note = if role.overlaps_with.trim().is_empty() {
                format!(
                    "Загрузка полезной работой всего {:.0}%.",
                    role.utilization_pct
                )
            } else {
                format!(
                    "Дублирование функций с «{}», загрузка {:.0}%.",
                    role.overlaps_with, role.utilization_pct
                )
            };
            items.push(EliminationItem {
                id: format!("elim-{}", seq),
                category: "Оргструктура и ФОТ".to_string(),
                title: format!("Устранить дублирование / простой роли «{}»", role.title),
                target: role.title.clone(),
                reason: overlap_note,
                monthly_savings: savings,
                hours_saved_weekly: 3.0,
                effort_score: 6,
                impact_score: 79,
                urgency: "Неделя 2".to_string(),
            });
            seq += 1;
        }
    }

    // 4. Payroll ratio vs industry benchmark
    if unit.payroll_to_revenue_pct > unit.benchmark_payroll_pct + 7.0 && profile.payroll > 0.0 {
        let excess_pct = (unit.payroll_to_revenue_pct - unit.benchmark_payroll_pct) / 100.0;
        let savings = round2(profile.monthly_revenue * excess_pct * 0.5);
        items.push(EliminationItem {
            id: format!("elim-{}", seq),
            category: "Финансы / ФОТ".to_string(),
            title: "Привести долю ФОТ к отраслевому бенчмарку (KPI + переменная часть)".to_string(),
            target: "Структура окладов".to_string(),
            reason: format!(
                "Текущий ФОТ {:.1}% от выручки против нормы {:.1}% для ниши «{}».",
                unit.payroll_to_revenue_pct,
                unit.benchmark_payroll_pct,
                profile.industry.label_ru()
            ),
            monthly_savings: savings,
            hours_saved_weekly: 1.5,
            effort_score: 7,
            impact_score: 84,
            urgency: "Неделя 3–4".to_string(),
        });
        seq += 1;
    }

    // 5. Owner operational trap
    if profile.owner_hours_per_week > 42.0 {
        let excess_hours = round2((profile.owner_hours_per_week - 25.0) * 0.65);
        let savings =
            round2(excess_hours * 4.33 * unit.owner_effective_hourly_rate.max(1_500.0) * 0.35);
        items.push(EliminationItem {
            id: format!("elim-{}", seq),
            category: "Время собственника".to_string(),
            title: "Снять собственника с операционной рутины и микроменеджмента".to_string(),
            target: "Ежедневные ручные проверки и эскалации".to_string(),
            reason: format!(
                "Собственник работает {:.0} ч/нед, блокируя масштабирование и стратегию. Заменить на дашборд отклонений (Exception-only management).",
                profile.owner_hours_per_week
            ),
            monthly_savings: savings,
            hours_saved_weekly: excess_hours,
            effort_score: 4,
            impact_score: 94,
            urgency: "Неделя 1–2".to_string(),
        });
    }

    items
}

fn build_process_redesign(
    profile: &BusinessProfile,
    bottleneck: Option<&BottleneckAnalysis>,
) -> ProcessRedesign {
    let mut ordered = profile.steps.clone();
    ordered.sort_by_key(|s| s.order);

    let mut before_min_total = 0.0f64;
    let mut after_min_total = 0.0f64;
    let mut manual_before = 0usize;
    let mut manual_after = 0usize;
    let mut redesigned_steps = Vec::new();
    let mut raci_summary = Vec::new();

    for step in &ordered {
        let before = round2(step.duration_minutes + step.wait_minutes);
        before_min_total += before;
        if step.is_manual {
            manual_before += 1;
        }

        let is_bottleneck = bottleneck.map(|b| b.step_id == step.id).unwrap_or(false);
        let (action, factor, trigger) =
            if step.approval_layers >= 2 && step.duration_minutes <= 25.0 {
                (
                    "eliminate",
                    0.15,
                    "Авто-правило по порогу суммы/маржи (без ручного апрува)".to_string(),
                )
            } else if step.is_manual && (is_bottleneck || step.volume_per_month >= 30.0) {
                (
                    "automate",
                    0.28,
                    format!(
                        "Webhook / n8n сценарий из «{}» → автогенерация и статус в CRM",
                        if step.tool.is_empty() {
                            "CRM"
                        } else {
                            &step.tool
                        }
                    ),
                )
            } else if step.wait_minutes > step.duration_minutes * 1.5 {
                (
                    "parallelize",
                    0.42,
                    "Параллельный запуск задач + авто-эскалация SLA через 30 мин".to_string(),
                )
            } else if step.rework_pct >= 12.0 {
                (
                    "merge",
                    0.58,
                    "Обязательный чеклист валидации на входе этапа (zero rework)".to_string(),
                )
            } else {
                if step.is_manual {
                    manual_after += 1;
                }
                (
                    "keep",
                    0.85,
                    "Стандартизованный SLA без изменений архитектуры".to_string(),
                )
            };

        let after = round2((before * factor).max(3.0));
        after_min_total += after;

        let kpi = format!(
            "SLA ≤ {:.0} мин | Брак ≤ {:.1}%",
            after,
            (step.rework_pct * 0.35).max(1.5)
        );

        redesigned_steps.push(RedesignedStep {
            order: step.order,
            name: step.name.clone(),
            owner_role: step.owner_role.clone(),
            action: action.to_string(),
            before_minutes: before,
            after_minutes: after,
            automation_trigger: trigger,
            kpi: kpi.clone(),
        });

        raci_summary.push(RaciRow {
            process_area: step.name.clone(),
            responsible: step.owner_role.clone(),
            accountable: if action == "eliminate" {
                "Авто-правило системы".to_string()
            } else {
                "Руководитель направления".to_string()
            },
            sla: format!("{:.0} мин", after),
            primary_kpi: kpi,
        });
    }

    let cycle_before_h = round2(before_min_total / 60.0);
    let cycle_after_h = round2(after_min_total / 60.0);
    let reduction_pct = if cycle_before_h > 0.0 {
        round2(((cycle_before_h - cycle_after_h) / cycle_before_h) * 100.0)
    } else {
        0.0
    };

    ProcessRedesign {
        cycle_time_before_hours: cycle_before_h,
        cycle_time_after_hours: cycle_after_h,
        cycle_time_reduction_pct: reduction_pct,
        manual_steps_before: manual_before,
        manual_steps_after: manual_after,
        steps: redesigned_steps,
        raci_summary,
    }
}

fn build_action_plan(
    eliminations: &[EliminationItem],
    bottleneck: Option<&BottleneckAnalysis>,
    redesign: &ProcessRedesign,
) -> Vec<ActionTask> {
    let mut tasks = Vec::new();

    for (idx, elim) in eliminations.iter().take(5).enumerate() {
        let horizon = match elim.effort_score {
            1..=2 => "48 часов",
            3..=4 => "Неделя 1",
            5..=6 => "Неделя 2",
            _ => "Неделя 3–4",
        };
        tasks.push(ActionTask {
            id: format!("task-elim-{}", idx + 1),
            horizon: horizon.to_string(),
            title: elim.title.clone(),
            owner: "Собственник / COO".to_string(),
            expected_monthly_gain: elim.monthly_savings,
            hours_freed_weekly: elim.hours_saved_weekly,
            impact_score: elim.impact_score,
            effort_score: elim.effort_score,
            steps_to_execute: vec![
                format!("Зафиксировать текущую точку отказа: {}", elim.target),
                format!("Внедрить изменение: {}", elim.reason),
                "Проверить метрику через 7 дней и зафиксировать экономию в дашборде.".to_string(),
            ],
        });
    }

    if let Some(b) = bottleneck {
        tasks.push(ActionTask {
            id: "task-bottleneck-unlock".to_string(),
            horizon: "Неделя 1".to_string(),
            title: format!("Расшить главное узкое горлышко: «{}»", b.step_name),
            owner: "Руководитель операций".to_string(),
            expected_monthly_gain: round2(
                b.monthly_revenue_at_risk * 0.45 + b.rework_cost_monthly * 0.7,
            ),
            hours_freed_weekly: 6.0,
            impact_score: 96,
            effort_score: 4,
            steps_to_execute: vec![
                b.unlock_prescription.clone(),
                "Установить дашборд контроля очереди по этапу и алерт при простое > 30 мин."
                    .to_string(),
                "Провести ретро-сверку конверсии через 14 дней.".to_string(),
            ],
        });
    }

    if redesign.manual_steps_before > redesign.manual_steps_after {
        tasks.push(ActionTask {
            id: "task-automation-sprint".to_string(),
            horizon: "Неделя 2".to_string(),
            title: format!(
                "Перевести {} ручных этапов на авто-триггеры (сокращение цикла на {:.0}%)",
                redesign.manual_steps_before - redesign.manual_steps_after,
                redesign.cycle_time_reduction_pct
            ),
            owner: "Техспециалист / Интегратор".to_string(),
            expected_monthly_gain: 0.0,
            hours_freed_weekly: 8.0,
            impact_score: 85,
            effort_score: 5,
            steps_to_execute: vec![
                "Развернуть webhook-связку (n8n/Make) для передачи данных без копипаста."
                    .to_string(),
                "Протестировать на 10 реальных сделках параллельно со старым потоком.".to_string(),
                "Отключить ручной ввод и закрепить новый SOP за командой.".to_string(),
            ],
        });
    }

    tasks.sort_by(|a, b| b.impact_score.cmp(&a.impact_score));
    tasks
}

fn generate_sops(
    profile: &BusinessProfile,
    bottleneck: Option<&BottleneckAnalysis>,
) -> Vec<SopDocument> {
    let mut sops = Vec::new();
    if let Some(b) = bottleneck {
        sops.push(SopDocument {
            title: format!("SOP-01: Бесперебойная обработка этапа «{}»", b.step_name),
            role: profile
                .steps
                .iter()
                .find(|s| s.id == b.step_id)
                .map(|s| s.owner_role.clone())
                .unwrap_or_else(|| "Ответственный менеджер".to_string()),
            trigger:
                "Поступление новой карточки/заказа в статус этапа (авто-уведомление в CRM/Telegram)"
                    .to_string(),
            sla: "Реакция ≤ 15 мин, завершение этапа по типовому шаблону без ручных согласований"
                .to_string(),
            checklist: vec![
                "Проверить полноту входных данных (чек-лист DoR: бюджет, контакт, техзадание)."
                    .to_string(),
                "Использовать утверждённый шаблон вместо сборки с нуля.".to_string(),
                "При отклонении выше лимита — эскалировать в 1 клик с готовым вариантом решения."
                    .to_string(),
                "Обновить статус и зафиксировать причину при любом отказе.".to_string(),
            ],
            forbidden_actions: vec![
                "Переносить данные вручную между мессенджерами и таблицами.".to_string(),
                "Держать задачу в очереди дольше SLA без комментария причины.".to_string(),
                "Отправлять клиенту документ без автопроверки обязательных полей.".to_string(),
            ],
        });
    }

    sops.push(SopDocument {
        title: "SOP-02: Еженедельный аудит маркетинговых каналов (Stop-Loss)".to_string(),
        role: "Маркетолог / Руководитель отдела продаж".to_string(),
        trigger: "Каждый понедельник в 10:00 (авто-выгрузка расходов и выручки)".to_string(),
        sla: "Решение по убыточным связкам принимается до 13:00 понедельника".to_string(),
        checklist: vec![
            "Сверить ROAS и чистую маржу по каждому каналу за последние 14 дней.".to_string(),
            "Каналы с ROAS < 1.8x и отрицательным вкладом ставить на паузу немедленно.".to_string(),
            "Перераспределить 70% освободившегося бюджета в каналы со статусом SCALE.".to_string(),
        ],
        forbidden_actions: vec![
            "Оценивать эффективность каналов по кликам и охватам вместо чистой прибыли."
                .to_string(),
            "Продлевать тесты убыточных гипотез без зафиксированного лимита потерь.".to_string(),
        ],
    });

    sops
}

fn generate_automations(
    profile: &BusinessProfile,
    redesign: &ProcessRedesign,
) -> Vec<AutomationBlueprint> {
    let mut blueprints = Vec::new();

    for step in redesign
        .steps
        .iter()
        .filter(|s| s.action == "automate" || s.action == "parallelize")
        .take(3)
    {
        let orig_hours = profile
            .steps
            .iter()
            .find(|o| o.name == step.name)
            .map(|o| ((o.duration_minutes * o.volume_per_month) / 60.0) * 0.65)
            .unwrap_or(12.0);

        blueprints.push(AutomationBlueprint {
            name: format!("Авто-конвейер: «{}»", step.name),
            trigger: format!("Смена статуса в CRM / Webhook на входе в «{}»", step.name),
            pipeline: vec![
                "1. Валидация обязательных полей заявки (если не хватает — авто-запрос клиенту/менеджеру).".to_string(),
                "2. Генерация документа/расчёта по шаблону из JSON-данных сделки.".to_string(),
                "3. Запись результата обратно в CRM + постановка таймера SLA.".to_string(),
                "4. Алерт руководителю только при нарушении SLA (Exception-only).".to_string(),
            ],
            stack_suggestion: "n8n / Make + CRM Webhook + Telegram Bot + Шаблонизатор документов".to_string(),
            hours_saved_monthly: round2(orig_hours.max(8.0)),
            estimated_build_hours: 4.0,
        });
    }

    if blueprints.is_empty() {
        blueprints.push(AutomationBlueprint {
            name: "Ежедневный пульс маржи и узких мест в Telegram".to_string(),
            trigger: "Cron 09:00 ежедневно + события оплаты/отказа".to_string(),
            pipeline: vec![
                "1. Сбор выручки, расходов и просроченных задач из CRM/таблиц.".to_string(),
                "2. Расчёт юнит-экономики и проверка лимита брака/возвратов.".to_string(),
                "3. Короткая сводка собственнику: 3 цифры и 1 отклонение, требующее внимания."
                    .to_string(),
            ],
            stack_suggestion: "Rust / n8n + Webhook CRM + Telegram Alert".to_string(),
            hours_saved_monthly: 14.0,
            estimated_build_hours: 3.0,
        });
    }

    blueprints
}

fn generate_diagnostic_questions(
    profile: &BusinessProfile,
    unit: &UnitEconomics,
    bottleneck: Option<&BottleneckAnalysis>,
) -> Vec<DiagnosticQuestion> {
    let mut qs = Vec::new();

    if profile.owner_hours_per_week > 40.0 {
        qs.push(DiagnosticQuestion {
            id: "q-owner-trap".to_string(),
            topic: "Делегирование".to_string(),
            question: "Какие 2 повторяющиеся задачи забирают у вас больше всего часов каждую неделю, но не требуют лично вашего стратегического решения?".to_string(),
            why_it_matters: "Позволит сразу перенести их в чеклист делегирования и рассчитать замену.".to_string(),
            quick_options: vec![
                "Ручной расчёт КП и проверка счетов".to_string(),
                "Контроль менеджеров и ответы по типовым вопросам".to_string(),
                "Сведение отчётов в таблицах".to_string(),
            ],
        });
    }

    if let Some(b) = bottleneck {
        qs.push(DiagnosticQuestion {
            id: "q-bottleneck".to_string(),
            topic: "Узкое горлышко".to_string(),
            question: format!("Почему на этапе «{}» возникает основная задержка ({:.0} мин простоя/обработки)? Это нехватка людей, ожидание клиента или ручное согласование?", b.step_name, b.lead_time_share_pct),
            why_it_matters: "Определяет, нужно ли убирать согласование, ставить авто-шаблон или менять SLA.".to_string(),
            quick_options: vec![
                "Ждём согласования руководителя".to_string(),
                "Долго собираем данные/расчёты вручную".to_string(),
                "Клиент пропадает без авто-напоминаний".to_string(),
            ],
        });
    }

    if !unit.unprofitable_channels.is_empty() {
        qs.push(DiagnosticQuestion {
            id: "q-channels".to_string(),
            topic: "Маркетинг".to_string(),
            question: format!("Почему вы продолжаете держать бюджет в убыточных каналах ({})? Там есть отложенный LTV или они не отслеживаются по чистой прибыли?", unit.unprofitable_channels.join(", ")),
            why_it_matters: "Если повторных покупок нет — отключение канала даст мгновенный плюс к чистой прибыли.".to_string(),
            quick_options: vec![
                "Повторных покупок почти нет — можно резать".to_string(),
                "Есть высокий LTV через 2–3 месяца".to_string(),
                "Не считали сквозную прибыль по этому каналу".to_string(),
            ],
        });
    }

    if profile.steps.is_empty() {
        qs.push(DiagnosticQuestion {
            id: "q-missing-steps".to_string(),
            topic: "Карта процесса".to_string(),
            question: "Из каких 4–6 шагов состоит путь клиента от заявки до получения результата и повторной продажи?".to_string(),
            why_it_matters: "Без пошаговой воронки невозможно точно локализовать узкое горлышко.".to_string(),
            quick_options: vec![
                "Заявка -> Квалификация -> КП -> Оплата -> Выполнение".to_string(),
                "Трафик -> Сайт -> Упаковка заказа -> Доставка".to_string(),
            ],
        });
    }

    qs
}

fn compute_health_score(
    profile: &BusinessProfile,
    unit: &UnitEconomics,
    bottleneck: Option<&BottleneckAnalysis>,
    monthly_waste: f64,
) -> u8 {
    let mut score = 84.0f64;

    if unit.net_margin_pct < unit.benchmark_net_margin_pct {
        score -= (unit.benchmark_net_margin_pct - unit.net_margin_pct).min(24.0);
    } else {
        score += 4.0;
    }

    if unit.payroll_to_revenue_pct > unit.benchmark_payroll_pct {
        score -= ((unit.payroll_to_revenue_pct - unit.benchmark_payroll_pct) * 0.7).min(15.0);
    }

    if profile.monthly_revenue > 0.0 {
        let waste_ratio_pct = (monthly_waste / profile.monthly_revenue) * 100.0;
        score -= (waste_ratio_pct * 0.85).min(22.0);
    }

    if profile.owner_hours_per_week > 45.0 {
        score -= ((profile.owner_hours_per_week - 45.0) * 0.45).min(10.0);
    }

    score -= (unit.unprofitable_channels.len() as f64 * 4.5).min(12.0);

    if let Some(b) = bottleneck {
        if b.severity_score > 70.0 {
            score -= 8.0;
        }
    }

    score.clamp(12.0, 98.0).round() as u8
}

/// Renders a complete, self-contained Markdown Audit Report for export.
pub fn render_markdown_report(workspace: &Workspace) -> String {
    let mut out = String::new();
    let p = &workspace.profile;
    let _ = writeln!(out, "# Операционный аудит: {}", p.name);
    let _ = writeln!(out, "- Ниша: {}", p.industry.label_ru());
    let _ = writeln!(
        out,
        "- Выручка: {:.0} {}/мес | Расходы: {:.0} {}/мес | Команда: {} чел.\n",
        p.monthly_revenue, p.currency, p.monthly_expenses, p.currency, p.team_size
    );

    let Some(a) = &workspace.audit else {
        let _ = writeln!(out, "_Аудит ещё не запущен._");
        return out;
    };

    let _ = writeln!(
        out,
        "## Сводка (Health Score: {}/100, Grade {})",
        a.health_score, a.grade
    );
    let _ = writeln!(out, "{}\n", a.executive_summary);
    let _ = writeln!(
        out,
        "- Найдено потерь: **{:.0} {}/мес**",
        a.monthly_waste_found, p.currency
    );
    let _ = writeln!(
        out,
        "- Прогноз экономии: **{:.0} {}/мес**",
        a.projected_monthly_savings, p.currency
    );
    let _ = writeln!(
        out,
        "- Годовой эффект EBITDA: **+{:.0} {}**",
        a.annual_ebitda_uplift, p.currency
    );
    let _ = writeln!(
        out,
        "- Высвобождение времени собственника: **{:.1} ч/нед**\n",
        a.owner_hours_freed_weekly
    );

    if let Some(b) = &a.bottleneck {
        let _ = writeln!(out, "## Главное узкое горлышко: {}", b.step_name);
        let _ = writeln!(
            out,
            "- Индекс критичности: {:.0}/100 | Доля в цикле: {:.1}%",
            b.severity_score, b.lead_time_share_pct
        );
        let _ = writeln!(
            out,
            "- Риск потерь выручки: {:.0} {}/мес",
            b.monthly_revenue_at_risk, p.currency
        );
        let _ = writeln!(out, "- Решение: {}\n", b.unlock_prescription);
    }

    let _ = writeln!(out, "## Что убрать прямо сейчас (Stop-List)");
    for item in &a.eliminations {
        let _ = writeln!(
            out,
            "- **[{}]** {} — экономия **{:.0} {}/мес** (~{:.1} ч/нед). Причина: {}",
            item.urgency,
            item.title,
            item.monthly_savings,
            p.currency,
            item.hours_saved_weekly,
            item.reason
        );
    }

    let _ = writeln!(
        out,
        "\n## Целевой процесс (Before -> After: {:.1} ч -> {:.1} ч, -{:.0}%)",
        a.process_redesign.cycle_time_before_hours,
        a.process_redesign.cycle_time_after_hours,
        a.process_redesign.cycle_time_reduction_pct
    );
    for st in &a.process_redesign.steps {
        let _ = writeln!(
            out,
            "{}. **{}** [{}] ({:.0} мин -> {:.0} мин) — {}",
            st.order,
            st.name,
            st.action.to_uppercase(),
            st.before_minutes,
            st.after_minutes,
            st.automation_trigger
        );
    }

    let _ = writeln!(out, "\n## Дорожная карта внедрения");
    for t in &a.action_plan {
        let done = if workspace.completed_task_ids.contains(&t.id) {
            "x"
        } else {
            " "
        };
        let _ = writeln!(
            out,
            "- [{}] **({})** {} — владелец: {}",
            done, t.horizon, t.title, t.owner
        );
    }

    out
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ChannelMetric, IndustryKind, TeamRole};

    #[test]
    fn audit_detects_bottleneck_bad_channels_and_what_if_improves_profit() {
        let profile = BusinessProfile {
            name: "Test B2B Studio".into(),
            industry: IndustryKind::B2bAgency,
            currency: "₽".into(),
            monthly_revenue: 2_000_000.0,
            monthly_expenses: 1_750_000.0,
            payroll: 1_100_000.0,
            leads_per_month: 80,
            avg_ticket: 150_000.0,
            gross_margin_pct: 55.0,
            owner_hours_per_week: 58.0,
            team_size: 10,
            steps: vec![
                ProcessStep {
                    id: "s1".into(),
                    order: 1,
                    name: "Квалификация лида".into(),
                    owner_role: "Менеджер".into(),
                    duration_minutes: 15.0,
                    wait_minutes: 45.0,
                    volume_per_month: 80.0,
                    conversion_pct: 70.0,
                    rework_pct: 5.0,
                    is_manual: true,
                    monthly_cost: 40_000.0,
                    approval_layers: 0,
                    tool: "AmoCRM".into(),
                },
                ProcessStep {
                    id: "s2".into(),
                    order: 2,
                    name: "Расчёт КП и сметы".into(),
                    owner_role: "Аккаунт + Техлид".into(),
                    duration_minutes: 90.0,
                    wait_minutes: 600.0,
                    volume_per_month: 55.0,
                    conversion_pct: 40.0,
                    rework_pct: 25.0,
                    is_manual: true,
                    monthly_cost: 160_000.0,
                    approval_layers: 3,
                    tool: "Excel + Telegram".into(),
                },
            ],
            channels: vec![
                ChannelMetric {
                    name: "Cold Outreach".into(),
                    monthly_spend: 120_000.0,
                    leads: 20,
                    deals: 1,
                    revenue: 100_000.0,
                    cogs_and_ops_cost: 45_000.0,
                },
                ChannelMetric {
                    name: "SEO + Рекомендации".into(),
                    monthly_spend: 60_000.0,
                    leads: 45,
                    deals: 10,
                    revenue: 1_400_000.0,
                    cogs_and_ops_cost: 500_000.0,
                },
            ],
            roles: vec![TeamRole {
                title: "Младший координатор".into(),
                headcount: 2,
                monthly_salary_total: 140_000.0,
                utilization_pct: 48.0,
                overlaps_with: "Аккаунт-менеджер".into(),
            }],
            ..Default::default()
        };

        let report = run_deterministic_audit(&profile, None);
        assert!(report.monthly_waste_found > 150_000.0);
        assert_eq!(report.bottleneck.as_ref().unwrap().step_id, "s2");
        assert!(report
            .unit_economics
            .unprofitable_channels
            .contains(&"Cold Outreach".to_string()));
        assert!(!report.eliminations.is_empty());
        assert!(report.process_redesign.cycle_time_reduction_pct > 20.0);

        let sim = simulate_what_if(
            &profile,
            &SimulationInput {
                automation_level_pct: 60.0,
                rework_reduction_pct: 50.0,
                cut_bad_channels_pct: 100.0,
                bottleneck_conversion_lift_pct: 20.0,
            },
        );
        assert!(sim.monthly_profit_delta > 0.0);
        assert!(sim.simulated_net_profit > sim.current_net_profit);
    }
}
