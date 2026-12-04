const state = {
  workspaces: [],
  presets: [],
  activeWorkspace: null,
  lang: "ru",
  llmConfig: null,
};

const I18N = {
  ru: {
    workspaces: "Мои бизнесы",
    quick_presets: "Демо-бизнесы (1 клик)",
    kpi_health: "Индекс здоровья",
    kpi_waste: "Потери и лишние траты",
    kpi_waste_sub: "можно вырезать за 14 дней",
    kpi_ebitda: "Потенциал EBITDA / год",
    kpi_owner: "Время собственника",
    kpi_cycle: "Цикл процесса",
  },
  en: {
    workspaces: "Workspaces",
    quick_presets: "1-Click Presets",
    kpi_health: "Health Score",
    kpi_waste: "Monthly Waste Found",
    kpi_waste_sub: "cuttable within 14 days",
    kpi_ebitda: "Annual EBITDA Uplift",
    kpi_owner: "Owner Time Freed",
    kpi_cycle: "Process Cycle Time",
  },
};

const $ = (sel) => document.querySelector(sel);
const $$ = (sel) => Array.from(document.querySelectorAll(sel));

async function api(url, opts = {}) {
  const res = await fetch(url, {
    headers: { "Content-Type": "application/json", ...(opts.headers || {}) },
    ...opts,
  });
  if (!res.ok) {
    let msg = `HTTP ${res.status}`;
    try {
      const err = await res.json();
      msg = err.error || msg;
    } catch {}
    throw new Error(msg);
  }
  if (res.status === 204) return null;
  const ct = res.headers.get("content-type") || "";
  return ct.includes("application/json") ? res.json() : res.text();
}

function fmtMoney(val, cur = "₽") {
  const n = Math.round(Number(val) || 0);
  return `${n.toLocaleString("ru-RU")} ${cur}`;
}

function showToast(msg, isErr = false) {
  const t = $("#toast");
  t.textContent = msg;
  t.style.background = isErr ? "#ef4444" : "#10b981";
  t.style.color = isErr ? "#fff" : "#03150e";
  t.classList.remove("hidden");
  clearTimeout(t._timer);
  t._timer = setTimeout(() => t.classList.add("hidden"), 3200);
}

function esc(str) {
  return String(str ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

async function init() {
  bindEvents();
  await Promise.all([loadPresets(), loadLlmStatus(), loadWorkspaces()]);
}

function bindEvents() {
  $$(".tab-btn").forEach((btn) => {
    btn.addEventListener("click", () => switchTab(btn.dataset.tab));
  });

  $$(".lang-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.lang = btn.dataset.lang;
      $$(".lang-btn").forEach((b) => b.classList.toggle("active", b === btn));
      applyI18n();
    });
  });

  $("#btn-run-audit").addEventListener("click", async () => {
    if (!state.activeWorkspace) return;
    try {
      $("#btn-run-audit").disabled = true;
      const ws = await api(
        `/api/workspaces/${state.activeWorkspace.id}/audit`,
        { method: "POST" },
      );
      state.activeWorkspace = ws;
      await loadWorkspaces(ws.id);
      renderWorkspace();
      showToast(
        ws.audit?.llm_enhanced
          ? "Аудит обновлён (Rust + LLM)"
          : "Аудит пересчитан движком Rust",
      );
    } catch (e) {
      showToast(e.message, true);
    } finally {
      $("#btn-run-audit").disabled = false;
    }
  });

  $("#btn-goto-csv").addEventListener("click", () => switchTab("editor"));
  $("#btn-export-md").addEventListener("click", () => {
    if (!state.activeWorkspace) return;
    window.location.href = `/api/workspaces/${state.activeWorkspace.id}/export`;
  });

  // Modals
  $("#btn-open-llm").addEventListener("click", () =>
    $("#llm-modal").classList.remove("hidden"),
  );
  $("#btn-close-llm").addEventListener("click", () =>
    $("#llm-modal").classList.add("hidden"),
  );
  $("#llm-form").addEventListener("submit", saveLlmSettings);
  $("#btn-clear-llm-key").addEventListener("click", clearLlmKey);

  $("#btn-new-business").addEventListener("click", () =>
    $("#new-biz-modal").classList.remove("hidden"),
  );
  $("#btn-close-new-biz").addEventListener("click", () =>
    $("#new-biz-modal").classList.add("hidden"),
  );
  $("#btn-cancel-new-biz").addEventListener("click", () =>
    $("#new-biz-modal").classList.add("hidden"),
  );
  $("#new-biz-form").addEventListener("submit", createCustomBusiness);

  // Simulator sliders
  ["sim-auto", "sim-rework", "sim-channels", "sim-conv"].forEach((id) => {
    $("#" + id).addEventListener("input", runSimulation);
  });

  // CSV Dropzone
  const dz = $("#csv-dropzone");
  const fileInput = $("#csv-file-input");
  dz.addEventListener("click", () => fileInput.click());
  dz.addEventListener("dragover", (e) => {
    e.preventDefault();
    dz.classList.add("dragover");
  });
  dz.addEventListener("dragleave", () => dz.classList.remove("dragover"));
  dz.addEventListener("drop", async (e) => {
    e.preventDefault();
    dz.classList.remove("dragover");
    if (e.dataTransfer.files[0]) await handleCsvFile(e.dataTransfer.files[0]);
  });
  fileInput.addEventListener("change", async () => {
    if (fileInput.files[0]) await handleCsvFile(fileInput.files[0]);
  });
  $("#btn-test-sample-csv").addEventListener("click", async () => {
    const csvText = await api("/api/samples/crm.csv");
    await uploadCsvContent("sample_crm_export.csv", csvText);
  });

  // Profile editor actions
  $("#btn-add-step").addEventListener("click", addEditorStepRow);
  $("#btn-add-channel").addEventListener("click", addEditorChannelRow);
  $("#btn-save-profile").addEventListener("click", saveEditedProfile);
  $("#btn-delete-workspace").addEventListener("click", deleteActiveWorkspace);

  // Custom Q&A
  $("#custom-qa-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const val = $("#custom-qa-input").value.trim();
    if (!val || !state.activeWorkspace) return;
    await submitQaAnswer("Уточнение от собственника", val);
    $("#custom-qa-input").value = "";
  });
}

function applyI18n() {
  const dict = I18N[state.lang] || I18N.ru;
  $$("[data-i18n]").forEach((el) => {
    const key = el.dataset.i18n;
    if (dict[key]) el.textContent = dict[key];
  });
}

function switchTab(tabId) {
  $$(".tab-btn").forEach((b) =>
    b.classList.toggle("active", b.dataset.tab === tabId),
  );
  $$(".tab-panel").forEach((p) =>
    p.classList.toggle("active", p.id === `tab-${tabId}`),
  );
}

async function loadPresets() {
  state.presets = await api("/api/presets");
  const container = $("#preset-list");
  container.innerHTML = state.presets
    .map(
      (p) => `
    <button class="preset-btn" data-preset="${esc(p.id)}">
      <strong>${esc(p.name)}</strong>
      <small>${esc(p.industry_label)} · ${fmtMoney(p.monthly_revenue, p.currency)}</small>
    </button>
  `,
    )
    .join("");
  $$(".preset-btn").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const ws = await api("/api/workspaces", {
        method: "POST",
        body: JSON.stringify({ preset_id: btn.dataset.preset }),
      });
      await loadWorkspaces(ws.id);
      showToast("Демо-бизнес загружен и проанализирован");
    });
  });
}

async function loadLlmStatus() {
  const cfg = await api("/api/settings/llm");
  state.llmConfig = cfg;
  $("#llm-provider").value = cfg.provider_name || "";
  $("#llm-base-url").value = cfg.base_url || "";
  $("#llm-model").value = cfg.model || "";
  $("#llm-status-dot").classList.toggle("online", !!cfg.has_api_key);
  $("#llm-status-label").textContent = cfg.has_api_key
    ? `LLM Connected (${cfg.model})`
    : "Rust Engine (Autonomous)";
}

async function saveLlmSettings(e) {
  e.preventDefault();
  try {
    await api("/api/settings/llm", {
      method: "PUT",
      body: JSON.stringify({
        provider_name: $("#llm-provider").value.trim(),
        base_url: $("#llm-base-url").value.trim(),
        model: $("#llm-model").value.trim(),
        api_key: $("#llm-api-key").value.trim() || null,
      }),
    });
    $("#llm-api-key").value = "";
    $("#llm-modal").classList.add("hidden");
    await loadLlmStatus();
    showToast("Настройки LLM сохранены");
  } catch (err) {
    showToast(err.message, true);
  }
}

async function clearLlmKey() {
  await api("/api/settings/llm", {
    method: "PUT",
    body: JSON.stringify({
      provider_name: $("#llm-provider").value.trim() || "OpenAI-Compatible",
      base_url: $("#llm-base-url").value.trim() || "https://api.openai.com/v1",
      model: $("#llm-model").value.trim() || "gpt-4o-mini",
      clear_api_key: true,
    }),
  });
  await loadLlmStatus();
  showToast("API-ключ удалён — активен автономный движок Rust");
}

async function loadWorkspaces(selectId = null) {
  state.workspaces = await api("/api/workspaces");
  const list = $("#workspace-list");
  list.innerHTML = state.workspaces
    .map((w) => {
      const isActive = selectId
        ? w.id === selectId
        : state.activeWorkspace?.id === w.id;
      const score = w.health_score ?? "--";
      return `
      <button class="ws-item ${isActive ? "active" : ""}" data-id="${esc(w.id)}">
        <div class="ws-item-top">
          <span class="ws-item-name">${esc(w.name)}</span>
          <span class="ws-score-pill">${score}</span>
        </div>
        <div class="ws-item-sub">
          <span>${fmtMoney(w.monthly_revenue, w.currency)}</span>
          <span class="text-danger">-${fmtMoney(w.monthly_waste_found || 0, w.currency)}</span>
        </div>
      </button>
    `;
    })
    .join("");

  $$(".ws-item").forEach((btn) => {
    btn.addEventListener("click", () => selectWorkspace(btn.dataset.id));
  });

  const targetId =
    selectId || state.activeWorkspace?.id || state.workspaces[0]?.id;
  if (targetId) {
    await selectWorkspace(targetId);
  }
}

async function selectWorkspace(id) {
  state.activeWorkspace = await api(`/api/workspaces/${id}`);
  $$(".ws-item").forEach((b) =>
    b.classList.toggle("active", b.dataset.id === id),
  );
  renderWorkspace();
}

async function createCustomBusiness(e) {
  e.preventDefault();
  const rev = Number($("#nb-revenue").value) || 0;
  const exp = Number($("#nb-expenses").value) || 0;
  const pain = $("#nb-pain").value.trim();
  const profile = {
    name: $("#nb-name").value.trim(),
    industry: $("#nb-industry").value,
    currency: "₽",
    monthly_revenue: rev,
    monthly_expenses: exp,
    payroll: Math.round(exp * 0.45),
    leads_per_month: 80,
    avg_ticket: Math.max(5000, Math.round(rev / 20)),
    gross_margin_pct:
      rev > 0 ? Math.max(15, Math.round(((rev - exp * 0.45) / rev) * 100)) : 45,
    owner_hours_per_week: Number($("#nb-hours").value) || 50,
    team_size: Number($("#nb-team").value) || 5,
    pain_points: pain ? [pain] : [],
    tools_used: ["CRM", "Таблицы", "Telegram"],
    steps: [
      {
        id: "st-1",
        order: 1,
        name: "Обработка входящей заявки",
        owner_role: "Менеджер",
        duration_minutes: 20,
        wait_minutes: 90,
        volume_per_month: 80,
        conversion_pct: 65,
        rework_pct: 8,
        is_manual: true,
        monthly_cost: 45000,
        approval_layers: 0,
        tool: "CRM",
      },
      {
        id: "st-2",
        order: 2,
        name: "Расчёт и согласование условий",
        owner_role: "Собственник / Менеджер",
        duration_minutes: 60,
        wait_minutes: 360,
        volume_per_month: 52,
        conversion_pct: 45,
        rework_pct: 18,
        is_manual: true,
        monthly_cost: 95000,
        approval_layers: 2,
        tool: "Excel + Telegram",
      },
      {
        id: "st-3",
        order: 3,
        name: "Исполнение и сдача результата",
        owner_role: "Производство / Специалист",
        duration_minutes: 180,
        wait_minutes: 240,
        volume_per_month: 24,
        conversion_pct: 88,
        rework_pct: 14,
        is_manual: true,
        monthly_cost: 120000,
        approval_layers: 1,
        tool: "Таблицы",
      },
    ],
    channels: [],
    roles: [],
    notes: "",
  };

  try {
    const ws = await api("/api/workspaces", {
      method: "POST",
      body: JSON.stringify({ profile }),
    });
    $("#new-biz-modal").classList.add("hidden");
    $("#new-biz-form").reset();
    await loadWorkspaces(ws.id);
    showToast("Бизнес создан, первичный аудит готов!");
  } catch (err) {
    showToast(err.message, true);
  }
}

function renderWorkspace() {
  const ws = state.activeWorkspace;
  if (!ws || !ws.audit) return;
  const p = ws.profile;
  const a = ws.audit;
  const cur = p.currency || "₽";

  $("#active-title").textContent = p.name;
  $("#active-industry").textContent = p.industry.toUpperCase();

  // Health ring
  const circumference = 213.6;
  const offset = circumference - (a.health_score / 100) * circumference;
  const ring = $("#health-ring-fg");
  ring.style.strokeDashoffset = offset;
  ring.style.stroke =
    a.health_score >= 70
      ? "#10b981"
      : a.health_score >= 50
        ? "#f59e0b"
        : "#ef4444";
  $("#kpi-health-score").textContent = a.health_score;
  $("#kpi-grade").textContent = `Grade ${a.grade}`;
  $("#kpi-margin-compare").textContent =
    `Маржа ${a.unit_economics.net_margin_pct}% (норма ${a.unit_economics.benchmark_net_margin_pct}%)`;

  $("#kpi-waste").textContent = fmtMoney(a.monthly_waste_found, cur);
  $("#kpi-ebitda").textContent = `+${fmtMoney(a.annual_ebitda_uplift, cur)}`;
  $("#kpi-monthly-gain").textContent =
    `+${fmtMoney(a.projected_monthly_savings + a.projected_revenue_uplift, cur)} / мес`;
  $("#kpi-owner-hours").textContent = `+${a.owner_hours_freed_weekly} ч/нед`;
  $("#kpi-owner-current").textContent =
    `Сейчас загрузка: ${p.owner_hours_per_week} ч/нед`;
  $("#kpi-cycle-time").textContent =
    `-${a.process_redesign.cycle_time_reduction_pct}%`;
  $("#kpi-manual-steps").textContent =
    `${a.process_redesign.cycle_time_before_hours}ч → ${a.process_redesign.cycle_time_after_hours}ч`;

  $("#executive-summary").textContent = a.executive_summary;
  const llmBox = $("#llm-verdict-box");
  if (a.llm_insights) {
    llmBox.classList.remove("hidden");
    llmBox.innerHTML = `<strong>🤖 Стратегический синтез (${esc(a.llm_insights.model_used)}):</strong> ${esc(a.llm_insights.executive_verdict)}
      ${a.llm_insights.non_obvious_cuts?.length ? `<ul>${a.llm_insights.non_obvious_cuts.map((c) => `<li>${esc(c)}</li>`).join("")}</ul>` : ""}`;
  } else {
    llmBox.classList.add("hidden");
  }

  renderBottleneck(a.bottleneck, cur);
  renderQuadrantChart(a.eliminations);
  renderEliminations(a.eliminations, cur);
  renderProcessSvg(a.process_redesign, a.bottleneck);
  renderProcessTable(a.process_redesign);
  renderUnitEconomics(a.unit_economics, cur);
  renderExecution(a, ws.completed_task_ids, cur);
  renderEditor(p, ws.csv_summary);
  renderInterview(a.diagnostic_questions, ws.qa_history, cur);
  runSimulation();
}

function renderBottleneck(bn, cur) {
  const box = $("#bottleneck-content");
  if (!bn) {
    $("#bn-severity").textContent = "Нет этапов";
    box.innerHTML = `<p class="muted-text">Добавьте этапы процесса или загрузите CSV, чтобы алгоритм Теории Ограничений нашёл узкое горлышко.</p>`;
    return;
  }
  $("#bn-severity").textContent = `Критичность ${bn.severity_score}/100`;
  box.innerHTML = `
    <div class="bn-hero">${esc(bn.step_name)}</div>
    <div class="bn-metrics">
      <div class="bn-stat"><small>Доля в цикле</small><strong>${bn.lead_time_share_pct}%</strong></div>
      <div class="bn-stat"><small>Выручка под риском</small><strong class="text-danger">${fmtMoney(bn.monthly_revenue_at_risk, cur)}</strong></div>
      <div class="bn-stat"><small>Цена брака/мес</small><strong class="text-amber">${fmtMoney(bn.rework_cost_monthly, cur)}</strong></div>
    </div>
    <ul class="bn-list">
      ${bn.root_causes.map((r) => `<li>${esc(r)}</li>`).join("")}
    </ul>
    <div class="bn-prescription">
      <strong>💊 Как расшить горлышко:</strong> ${esc(bn.unlock_prescription)}
    </div>
  `;
}

function renderQuadrantChart(items) {
  const el = $("#quadrant-chart");
  const w = 520,
    h = 260,
    pad = 34;
  const dots = items
    .map((it, idx) => {
      const x = pad + (it.effort_score / 10) * (w - pad * 2);
      const y = h - pad - (it.impact_score / 100) * (h - pad * 2);
      const color =
        it.effort_score <= 4
          ? "#10b981"
          : it.impact_score >= 85
            ? "#06b6d4"
            : "#f59e0b";
      return `
        <g>
          <circle cx="${x}" cy="${y}" r="8" fill="${color}" fill-opacity="0.85" stroke="#080a0f" stroke-width="2">
            <title>${esc(it.title)} (Impact: ${it.impact_score}, Effort: ${it.effort_score})</title>
          </circle>
          <text x="${x}" y="${y + 3}" text-anchor="middle" fill="#080a0f" font-size="9" font-weight="800">${idx + 1}</text>
        </g>
      `;
    })
    .join("");

  el.innerHTML = `
    <svg viewBox="0 0 ${w} ${h}" width="100%" height="240">
      <rect x="${pad}" y="${pad}" width="${(w - pad * 2) / 2}" height="${(h - pad * 2) / 2}" fill="rgba(16,185,129,0.08)" />
      <line x1="${pad}" y1="${h / 2}" x2="${w - pad}" y2="${h / 2}" stroke="#2a344c" stroke-dasharray="4 4"/>
      <line x1="${w / 2}" y1="${pad}" x2="${w / 2}" y2="${h - pad}" stroke="#2a344c" stroke-dasharray="4 4"/>
      <rect x="${pad}" y="${pad}" width="${w - pad * 2}" height="${h - pad * 2}" fill="none" stroke="#323e59"/>
      <text x="${pad + 8}" y="${pad + 16}" fill="#34d399" font-size="10" font-weight="700">QUICK WINS (Делать сразу)</text>
      <text x="${w - pad - 8}" y="${pad + 16}" text-anchor="end" fill="#22d3ee" font-size="10" font-weight="700">STRATEGIC BETS</text>
      <text x="${w / 2}" y="${h - 8}" text-anchor="middle" fill="#8b97b0" font-size="10">Сложность внедрения (Effort 1 → 10)</text>
      <text x="12" y="${h / 2}" transform="rotate(-90 12 ${h / 2})" text-anchor="middle" fill="#8b97b0" font-size="10">Эффект (Impact)</text>
      ${dots}
    </svg>
  `;
}

function renderEliminations(items, cur) {
  $("#elim-count").textContent = `${items.length} пунктов`;
  const grid = $("#eliminations-grid");
  if (!items.length) {
    grid.innerHTML = `<p class="muted-text">Критичных потерь не обнаружено. Добавьте больше этапов или каналов для глубокого поиска.</p>`;
    return;
  }
  grid.innerHTML = items
    .map(
      (it, idx) => `
    <div class="elim-card">
      <div class="elim-top">
        <span class="elim-cat">#${idx + 1} · ${esc(it.category)}</span>
        <span class="badge badge-danger">${esc(it.urgency)}</span>
      </div>
      <div class="elim-title">${esc(it.title)}</div>
      <div class="elim-reason">${esc(it.reason)}</div>
      <div class="elim-footer">
        <span class="elim-savings">+${fmtMoney(it.monthly_savings, cur)}/мес</span>
        <span class="muted-text">⏱ ${it.hours_saved_weekly} ч/нед · Effort ${it.effort_score}/10</span>
      </div>
    </div>
  `,
    )
    .join("");
}

function renderProcessSvg(redesign, bottleneck) {
  $("#cycle-reduction-badge").textContent =
    `Цикл: ${redesign.cycle_time_before_hours}ч → ${redesign.cycle_time_after_hours}ч (-${redesign.cycle_time_reduction_pct}%)`;
  const wrap = $("#process-svg-flow");
  if (!redesign.steps.length) {
    wrap.innerHTML = `<p class="muted-text">Нет этапов процесса.</p>`;
    return;
  }

  const nodeW = 190,
    gap = 36,
    startX = 16;
  const totalW = Math.max(
    700,
    startX * 2 + redesign.steps.length * (nodeW + gap) - gap,
  );
  const actionColor = {
    eliminate: "#ef4444",
    automate: "#10b981",
    parallelize: "#06b6d4",
    merge: "#818cf8",
    keep: "#64748b",
  };

  const renderRow = (yBase, isAfter) =>
    redesign.steps
      .map((st, idx) => {
        const x = startX + idx * (nodeW + gap);
        const isBn = bottleneck && bottleneck.step_name === st.name;
        const stroke = isAfter
          ? actionColor[st.action] || "#10b981"
          : isBn
            ? "#f59e0b"
            : "#323e59";
        const mins = isAfter ? st.after_minutes : st.before_minutes;
        const tag = isAfter
          ? st.action.toUpperCase()
          : isBn
            ? "BOTTLENECK"
            : "AS-IS";
        const arrow =
          idx < redesign.steps.length - 1
            ? `<line x1="${x + nodeW}" y1="${yBase + 38}" x2="${x + nodeW + gap - 4}" y2="${yBase + 38}" stroke="#475569" stroke-width="2" marker-end="url(#arrow)" />`
            : "";

        return `
          <g>
            <rect x="${x}" y="${yBase}" width="${nodeW}" height="76" rx="10" fill="#111622" stroke="${stroke}" stroke-width="${isBn && !isAfter ? 2.5 : 1.5}" />
            <text x="${x + 10}" y="${yBase + 20}" fill="${stroke}" font-size="10" font-weight="800">${esc(tag)}</text>
            <text x="${x + nodeW - 10}" y="${yBase + 20}" text-anchor="end" fill="#e6ebf5" font-size="11" font-weight="700">${Math.round(mins)} мин</text>
            <text x="${x + 10}" y="${yBase + 40}" fill="#e6ebf5" font-size="12" font-weight="700">${esc(st.name.slice(0, 22))}</text>
            <text x="${x + 10}" y="${yBase + 60}" fill="#8b97b0" font-size="10">${esc(st.owner_role.slice(0, 24))}</text>
            ${arrow}
          </g>
        `;
      })
      .join("");

  wrap.innerHTML = `
    <svg viewBox="0 0 ${totalW} 230" width="${totalW}" height="230">
      <defs>
        <marker id="arrow" markerWidth="8" markerHeight="8" refX="6" refY="3" orient="auto">
          <path d="M0,0 L0,6 L6,3 z" fill="#475569" />
        </marker>
      </defs>
      <text x="16" y="18" fill="#f59e0b" font-size="11" font-weight="800">AS-IS (ТЕКУЩИЙ ПОТОК: ${redesign.cycle_time_before_hours} ч)</text>
      ${renderRow(28, false)}
      <text x="16" y="132" fill="#10b981" font-size="11" font-weight="800">TO-BE (ЦЕЛЕВОЙ ПРОЦЕСС: ${redesign.cycle_time_after_hours} ч)</text>
      ${renderRow(142, true)}
    </svg>
  `;
}

function renderProcessTable(redesign) {
  const table = $("#process-redesign-table");
  table.innerHTML = `
    <thead>
      <tr>
        <th>#</th><th>Этап</th><th>Действие</th><th>Было → Стало</th><th>Механика / Триггер</th><th>Ответственный</th><th>KPI / SLA</th>
      </tr>
    </thead>
    <tbody>
      ${redesign.steps
        .map(
          (st) => `
        <tr>
          <td>${st.order}</td>
          <td><strong>${esc(st.name)}</strong></td>
          <td><span class="badge badge-${st.action === "eliminate" ? "danger" : st.action === "automate" ? "success" : "cyan"}">${esc(st.action.toUpperCase())}</span></td>
          <td>${Math.round(st.before_minutes)} мин → <strong class="text-success">${Math.round(st.after_minutes)} мин</strong></td>
          <td>${esc(st.automation_trigger)}</td>
          <td>${esc(st.owner_role)}</td>
          <td>${esc(st.kpi)}</td>
        </tr>
      `,
        )
        .join("")}
    </tbody>
  `;
}

function renderUnitEconomics(u, cur) {
  const bars = $("#unit-economics-bars");
  const rows = [
    {
      label: "Чистая маржа",
      val: `${u.net_margin_pct}%`,
      bench: `норма ${u.benchmark_net_margin_pct}%`,
      pct: Math.max(0, Math.min(100, u.net_margin_pct * 2)),
      ok: u.net_margin_pct >= u.benchmark_net_margin_pct,
    },
    {
      label: "Доля ФОТ в выручке",
      val: `${u.payroll_to_revenue_pct}%`,
      bench: `норма ≤ ${u.benchmark_payroll_pct}%`,
      pct: Math.min(100, u.payroll_to_revenue_pct),
      ok: u.payroll_to_revenue_pct <= u.benchmark_payroll_pct,
    },
    {
      label: "Выручка на 1 сотрудника",
      val: fmtMoney(u.revenue_per_employee, cur),
      bench: "в месяц",
      pct: 70,
      ok: true,
    },
    {
      label: "Эффективный час собственника",
      val: fmtMoney(u.owner_effective_hourly_rate, cur),
      bench: "чистая прибыль / часы",
      pct: 65,
      ok: true,
    },
    {
      label: "Blended CAC (стоимость сделки)",
      val: fmtMoney(u.blended_cac, cur),
      bench: "по каналам",
      pct: 55,
      ok: true,
    },
  ];

  bars.innerHTML = rows
    .map(
      (r) => `
    <div class="unit-row">
      <div class="unit-row-top">
        <span>${r.label} <small class="muted-text">(${r.bench})</small></span>
        <strong class="${r.ok ? "text-success" : "text-danger"}">${r.val}</strong>
      </div>
      <div class="bar-track">
        <div class="bar-fill" style="width:${r.pct}%; background:${r.ok ? "#10b981" : "#ef4444"}"></div>
      </div>
    </div>
  `,
    )
    .join("");

  const tbl = $("#channels-audit-table");
  if (!u.channel_breakdown.length) {
    tbl.innerHTML = `<tbody><tr><td class="muted-text">Каналы привлечения не заданы — добавьте их во вкладке «Загрузить бизнес / CSV».</td></tr></tbody>`;
    return;
  }
  tbl.innerHTML = `
    <thead>
      <tr><th>Канал</th><th>Расход</th><th>Выручка</th><th>Чистый вклад</th><th>ROAS</th><th>CAC</th><th>Конверсия</th><th>Вердикт</th></tr>
    </thead>
    <tbody>
      ${u.channel_breakdown
        .map((c) => {
          const b =
            c.verdict === "CUT"
              ? "danger"
              : c.verdict === "SCALE"
                ? "success"
                : "amber";
          return `
          <tr>
            <td><strong>${esc(c.name)}</strong></td>
            <td>${fmtMoney(c.spend, cur)}</td>
            <td>${fmtMoney(c.revenue, cur)}</td>
            <td class="${c.net_contribution >= 0 ? "text-success" : "text-danger"}">${fmtMoney(c.net_contribution, cur)}</td>
            <td>${c.roas}x</td>
            <td>${fmtMoney(c.cac, cur)}</td>
            <td>${c.conversion_pct}%</td>
            <td><span class="badge badge-${b}">${c.verdict}</span></td>
          </tr>
        `;
        })
        .join("")}
    </tbody>
  `;
}

async function runSimulation() {
  if (!state.activeWorkspace) return;
  const payload = {
    automation_level_pct: Number($("#sim-auto").value),
    rework_reduction_pct: Number($("#sim-rework").value),
    cut_bad_channels_pct: Number($("#sim-channels").value),
    bottleneck_conversion_lift_pct: Number($("#sim-conv").value),
  };
  $("#val-auto").textContent = `${payload.automation_level_pct}%`;
  $("#val-rework").textContent = `${payload.rework_reduction_pct}%`;
  $("#val-channels").textContent = `${payload.cut_bad_channels_pct}%`;
  $("#val-conv").textContent = `${payload.bottleneck_conversion_lift_pct}%`;

  try {
    const res = await api(
      `/api/workspaces/${state.activeWorkspace.id}/simulate`,
      {
        method: "POST",
        body: JSON.stringify(payload),
      },
    );
    const cur = state.activeWorkspace.profile.currency || "₽";
    $("#sim-results").innerHTML = `
      <div class="sim-box"><small>Новая чистая прибыль / мес</small><strong class="text-success">${fmtMoney(res.simulated_net_profit, cur)}</strong></div>
      <div class="sim-box"><small>Прирост прибыли / мес</small><strong class="text-cyan">+${fmtMoney(res.monthly_profit_delta, cur)}</strong></div>
      <div class="sim-box"><small>Новая чистая маржа</small><strong>${res.simulated_net_margin_pct}%</strong></div>
      <div class="sim-box"><small>Окупаемость изменений</small><strong class="text-amber">${res.payback_weeks} нед.</strong></div>
      <div class="sim-box"><small>Загрузка собственника</small><strong>${res.owner_hours_per_week_after} ч/нед</strong></div>
      <div class="sim-box"><small>Длительность цикла</small><strong>${res.cycle_time_hours_after} ч</strong></div>
    `;
  } catch {}
}

function renderExecution(a, completedIds, cur) {
  const doneSet = new Set(completedIds || []);
  const doneCount = a.action_plan.filter((t) => doneSet.has(t.id)).length;
  const total = a.action_plan.length;
  const pct = total ? Math.round((doneCount / total) * 100) : 0;

  $("#roadmap-progress-text").textContent =
    `${doneCount} / ${total} выполнено (${pct}%)`;
  $("#roadmap-progress-fill").style.width = `${pct}%`;

  const list = $("#action-plan-list");
  list.innerHTML = a.action_plan
    .map((t) => {
      const done = doneSet.has(t.id);
      return `
      <div class="task-card ${done ? "done" : ""}" data-task-id="${esc(t.id)}">
        <input type="checkbox" class="task-check" ${done ? "checked" : ""} />
        <div class="task-body">
          <div class="task-top">
            <div>
              <span class="badge badge-cyan">${esc(t.horizon)}</span>
              <strong>${esc(t.title)}</strong>
            </div>
            <span class="text-success">${t.expected_monthly_gain > 0 ? `+${fmtMoney(t.expected_monthly_gain, cur)}/мес` : `⏱ ${t.hours_freed_weekly} ч/нед`}</span>
          </div>
          <ol class="task-steps">${t.steps_to_execute.map((s) => `<li>${esc(s)}</li>`).join("")}</ol>
        </div>
      </div>
    `;
    })
    .join("");

  $$(".task-card").forEach((card) => {
    card.addEventListener("click", async () => {
      const ws = await api(
        `/api/workspaces/${state.activeWorkspace.id}/tasks/${card.dataset.taskId}/toggle`,
        {
          method: "POST",
        },
      );
      state.activeWorkspace = ws;
      renderExecution(ws.audit, ws.completed_task_ids, cur);
    });
  });

  $("#sops-list").innerHTML = a.sops
    .map(
      (s) => `
    <div class="sop-card">
      <h4>${esc(s.title)}</h4>
      <div class="muted-text">Роль: <strong>${esc(s.role)}</strong> · SLA: ${esc(s.sla)}</div>
      <p><strong>Триггер:</strong> ${esc(s.trigger)}</p>
      <strong>Чек-лист:</strong>
      <ul>${s.checklist.map((c) => `<li>${esc(c)}</li>`).join("")}</ul>
      <strong class="text-danger">Запрещено:</strong>
      <ul>${s.forbidden_actions.map((f) => `<li>${esc(f)}</li>`).join("")}</ul>
    </div>
  `,
    )
    .join("");

  $("#automations-list").innerHTML = a.automations
    .map(
      (au) => `
    <div class="sop-card">
      <h4>${esc(au.name)}</h4>
      <div class="muted-text">Экономия: <strong class="text-success">${au.hours_saved_monthly} ч/мес</strong> · Настройка: ~${au.estimated_build_hours} ч</div>
      <p><strong>Триггер:</strong> ${esc(au.trigger)}</p>
      <p><strong>Стек:</strong> <span class="badge badge-cyan">${esc(au.stack_suggestion)}</span></p>
      <ul>${au.pipeline.map((p) => `<li>${esc(p)}</li>`).join("")}</ul>
    </div>
  `,
    )
    .join("");
}

function renderEditor(p, csvSummary) {
  $("#f-name").value = p.name || "";
  $("#f-industry").value = p.industry || "custom";
  $("#f-currency").value = p.currency || "₽";
  $("#f-revenue").value = p.monthly_revenue || 0;
  $("#f-expenses").value = p.monthly_expenses || 0;
  $("#f-payroll").value = p.payroll || 0;
  $("#f-margin").value = p.gross_margin_pct || 45;
  $("#f-ticket").value = p.avg_ticket || 0;
  $("#f-leads").value = p.leads_per_month || 0;
  $("#f-team").value = p.team_size || 1;
  $("#f-owner-hours").value = p.owner_hours_per_week || 40;
  $("#f-pains").value = (p.pain_points || []).join("\n");
  $("#f-tools").value = (p.tools_used || []).join(", ");

  const stepsTbl = $("#steps-editor-table");
  stepsTbl.innerHTML = `
    <thead>
      <tr><th>Этап</th><th>Роль</th><th>Работа (мин)</th><th>Ожидание (мин)</th><th>Объём/мес</th><th>Конверсия %</th><th>Брак %</th><th>Ручной?</th><th>Затраты/мес</th><th>Согласований</th><th></th></tr>
    </thead>
    <tbody id="steps-editor-body"></tbody>
  `;
  (p.steps || []).forEach((s) => appendStepRow(s));

  const chTbl = $("#channels-editor-table");
  chTbl.innerHTML = `
    <thead>
      <tr><th>Канал</th><th>Расход/мес</th><th>Лидов</th><th>Сделок</th><th>Выручка</th><th>Себестоимость/Операц.</th><th></th></tr>
    </thead>
    <tbody id="channels-editor-body"></tbody>
  `;
  (p.channels || []).forEach((c) => appendChannelRow(c));

  const csvBox = $("#csv-summary-box");
  if (csvSummary) {
    csvBox.innerHTML = `
      <div class="sop-card">
        <h4>📊 Загружен файл: ${esc(csvSummary.filename)} (${csvSummary.rows_parsed} строк · ${esc(csvSummary.detected_kind)})</h4>
        <ul>${csvSummary.key_findings.map((k) => `<li>${esc(k)}</li>`).join("")}</ul>
      </div>
    `;
  } else {
    csvBox.innerHTML = "";
  }
}

function appendStepRow(s = {}) {
  const tr = document.createElement("tr");
  tr.innerHTML = `
    <td><input class="st-name" value="${esc(s.name || "Новый этап")}" /></td>
    <td><input class="st-role" value="${esc(s.owner_role || "Менеджер")}" /></td>
    <td><input type="number" class="st-dur" value="${s.duration_minutes ?? 30}" /></td>
    <td><input type="number" class="st-wait" value="${s.wait_minutes ?? 60}" /></td>
    <td><input type="number" class="st-vol" value="${s.volume_per_month ?? 40}" /></td>
    <td><input type="number" class="st-conv" value="${s.conversion_pct ?? 70}" /></td>
    <td><input type="number" class="st-rew" value="${s.rework_pct ?? 10}" /></td>
    <td><input type="checkbox" class="st-man" ${s.is_manual !== false ? "checked" : ""} /></td>
    <td><input type="number" class="st-cost" value="${s.monthly_cost ?? 35000}" /></td>
    <td><input type="number" class="st-app" value="${s.approval_layers ?? 1}" /></td>
    <td><button type="button" class="btn-icon btn-del-row">×</button></td>
  `;
  tr.querySelector(".btn-del-row").addEventListener("click", () => tr.remove());
  $("#steps-editor-body").appendChild(tr);
}

function addEditorStepRow() {
  appendStepRow();
}

function appendChannelRow(c = {}) {
  const tr = document.createElement("tr");
  tr.innerHTML = `
    <td><input class="ch-name" value="${esc(c.name || "Новый канал")}" /></td>
    <td><input type="number" class="ch-spend" value="${c.monthly_spend ?? 50000}" /></td>
    <td><input type="number" class="ch-leads" value="${c.leads ?? 50}" /></td>
    <td><input type="number" class="ch-deals" value="${c.deals ?? 5}" /></td>
    <td><input type="number" class="ch-rev" value="${c.revenue ?? 150000}" /></td>
    <td><input type="number" class="ch-cogs" value="${c.cogs_and_ops_cost ?? 60000}" /></td>
    <td><button type="button" class="btn-icon btn-del-row">×</button></td>
  `;
  tr.querySelector(".btn-del-row").addEventListener("click", () => tr.remove());
  $("#channels-editor-body").appendChild(tr);
}

function addEditorChannelRow() {
  appendChannelRow();
}

async function saveEditedProfile() {
  if (!state.activeWorkspace) return;
  const orig = state.activeWorkspace.profile;
  const steps = $$("#steps-editor-body tr").map((tr, idx) => ({
    id: `step-${idx + 1}`,
    order: idx + 1,
    name: tr.querySelector(".st-name").value.trim(),
    owner_role: tr.querySelector(".st-role").value.trim(),
    duration_minutes: Number(tr.querySelector(".st-dur").value) || 0,
    wait_minutes: Number(tr.querySelector(".st-wait").value) || 0,
    volume_per_month: Number(tr.querySelector(".st-vol").value) || 0,
    conversion_pct: Number(tr.querySelector(".st-conv").value) || 0,
    rework_pct: Number(tr.querySelector(".st-rew").value) || 0,
    is_manual: tr.querySelector(".st-man").checked,
    monthly_cost: Number(tr.querySelector(".st-cost").value) || 0,
    approval_layers: Number(tr.querySelector(".st-app").value) || 0,
    tool: "",
  }));

  const channels = $$("#channels-editor-body tr").map((tr) => ({
    name: tr.querySelector(".ch-name").value.trim(),
    monthly_spend: Number(tr.querySelector(".ch-spend").value) || 0,
    leads: Number(tr.querySelector(".ch-leads").value) || 0,
    deals: Number(tr.querySelector(".ch-deals").value) || 0,
    revenue: Number(tr.querySelector(".ch-rev").value) || 0,
    cogs_and_ops_cost: Number(tr.querySelector(".ch-cogs").value) || 0,
  }));

  const updated = {
    ...orig,
    name: $("#f-name").value.trim(),
    industry: $("#f-industry").value,
    currency: $("#f-currency").value.trim() || "₽",
    monthly_revenue: Number($("#f-revenue").value) || 0,
    monthly_expenses: Number($("#f-expenses").value) || 0,
    payroll: Number($("#f-payroll").value) || 0,
    gross_margin_pct: Number($("#f-margin").value) || 40,
    avg_ticket: Number($("#f-ticket").value) || 0,
    leads_per_month: Number($("#f-leads").value) || 0,
    team_size: Number($("#f-team").value) || 1,
    owner_hours_per_week: Number($("#f-owner-hours").value) || 40,
    pain_points: $("#f-pains")
      .value.split("\n")
      .map((s) => s.trim())
      .filter(Boolean),
    tools_used: $("#f-tools")
      .value.split(",")
      .map((s) => s.trim())
      .filter(Boolean),
    steps,
    channels,
  };

  try {
    const ws = await api(`/api/workspaces/${state.activeWorkspace.id}`, {
      method: "PUT",
      body: JSON.stringify(updated),
    });
    state.activeWorkspace = ws;
    await loadWorkspaces(ws.id);
    switchTab("diagnosis");
    showToast("Модель бизнеса сохранена и аудит обновлён!");
  } catch (err) {
    showToast(err.message, true);
  }
}

async function deleteActiveWorkspace() {
  if (!state.activeWorkspace) return;
  if (state.workspaces.length <= 1) {
    showToast("Нельзя удалить последний бизнес", true);
    return;
  }
  await api(`/api/workspaces/${state.activeWorkspace.id}`, {
    method: "DELETE",
  });
  state.activeWorkspace = null;
  await loadWorkspaces();
  showToast("Бизнес удалён");
}

async function handleCsvFile(file) {
  const text = await file.text();
  await uploadCsvContent(file.name, text);
}

async function uploadCsvContent(filename, content) {
  if (!state.activeWorkspace) return;
  try {
    const ws = await api(`/api/workspaces/${state.activeWorkspace.id}/csv`, {
      method: "POST",
      body: JSON.stringify({
        filename,
        content,
        merge_into_profile: $("#csv-merge-profile").checked,
      }),
    });
    state.activeWorkspace = ws;
    await loadWorkspaces(ws.id);
    showToast(`CSV «${filename}» проанализирован!`);
  } catch (err) {
    showToast(err.message, true);
  }
}

function renderInterview(questions, history, cur) {
  const qList = $("#diagnostic-questions-list");
  qList.innerHTML = questions.length
    ? questions
        .map(
          (q) => `
      <div class="question-card">
        <div class="ws-item-top">
          <span class="badge badge-amber">${esc(q.topic)}</span>
        </div>
        <strong>${esc(q.question)}</strong>
        <div class="muted-text">${esc(q.why_it_matters)}</div>
        <div class="quick-chips">
          ${q.quick_options.map((opt) => `<button type="button" class="chip-btn" data-q="${esc(q.question)}" data-a="${esc(opt)}">${esc(opt)}</button>`).join("")}
        </div>
      </div>
    `,
        )
        .join("")
    : `<p class="muted-text">Критичных слепых зон не осталось.</p>`;

  $$(".chip-btn").forEach((btn) => {
    btn.addEventListener("click", () =>
      submitQaAnswer(btn.dataset.q, btn.dataset.a),
    );
  });

  const hList = $("#qa-history-list");
  hList.innerHTML = history?.length
    ? history
        .map(
          (h) => `
      <div class="qa-turn">
        <div class="muted-text">${esc(h.question)}</div>
        <div><strong>Ответ:</strong> ${esc(h.answer)}</div>
        <div class="text-cyan" style="margin-top:4px">🤖 ${esc(h.agent_reaction)}</div>
        ${h.delta_savings_discovered > 0 ? `<div class="text-success">+${fmtMoney(h.delta_savings_discovered, cur)}/мес найдено</div>` : ""}
      </div>
    `,
        )
        .join("")
    : `<p class="muted-text">Ответьте на любой вопрос слева или допишите факт о бизнесе ниже.</p>`;
}

async function submitQaAnswer(question, answer) {
  if (!state.activeWorkspace) return;
  try {
    const ws = await api(`/api/workspaces/${state.activeWorkspace.id}/qa`, {
      method: "POST",
      body: JSON.stringify({ question, answer }),
    });
    state.activeWorkspace = ws;
    await loadWorkspaces(ws.id);
    showToast("Ответ учтён в модели аудита!");
  } catch (err) {
    showToast(err.message, true);
  }
}

init().catch((err) => showToast(err.message, true));
