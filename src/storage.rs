use crate::error::{AppError, AppResult};
use crate::models::{LlmConfig, Workspace, WorkspaceSummary};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio::sync::RwLock;

#[derive(Debug, Serialize, Deserialize, Default)]
struct PersistedState {
    workspaces: HashMap<String, Workspace>,
    llm_config: LlmConfig,
}

/// Thread-safe, atomic JSON file storage backend.
pub struct Store {
    data_file: PathBuf,
    state: RwLock<PersistedState>,
}

impl Store {
    /// Load existing state from `data_dir/store.json` or initialize defaults.
    pub async fn open(data_dir: impl AsRef<Path>) -> AppResult<Self> {
        let dir = data_dir.as_ref();
        tokio::fs::create_dir_all(dir).await?;
        let data_file = dir.join("store.json");

        let mut state = if tokio::fs::try_exists(&data_file).await? {
            let raw = tokio::fs::read_to_string(&data_file).await?;
            if raw.trim().is_empty() {
                PersistedState::default()
            } else {
                serde_json::from_str::<PersistedState>(&raw)?
            }
        } else {
            PersistedState::default()
        };

        // Allow environment variables to seed LLM config if not yet configured.
        if state.llm_config.base_url.trim().is_empty() {
            state.llm_config.base_url = std::env::var("LLM_BASE_URL")
                .unwrap_or_else(|_| "https://api.openai.com/v1".to_string());
        }
        if state.llm_config.model.trim().is_empty() {
            state.llm_config.model =
                std::env::var("LLM_MODEL").unwrap_or_else(|_| "gpt-4o-mini".to_string());
        }
        if state.llm_config.provider_name.trim().is_empty() {
            state.llm_config.provider_name = "OpenAI-Compatible".to_string();
        }
        if state.llm_config.api_key.trim().is_empty() {
            if let Ok(key) = std::env::var("LLM_API_KEY") {
                state.llm_config.api_key = key;
            }
        }

        let store = Self {
            data_file,
            state: RwLock::new(state),
        };
        store.persist().await?;
        Ok(store)
    }

    async fn persist(&self) -> AppResult<()> {
        let serialized = {
            let guard = self.state.read().await;
            serde_json::to_string_pretty(&*guard)?
        };
        let tmp_path = self.data_file.with_extension("json.tmp");
        tokio::fs::write(&tmp_path, serialized).await?;
        tokio::fs::rename(&tmp_path, &self.data_file).await?;
        Ok(())
    }

    pub async fn list_workspaces(&self) -> Vec<WorkspaceSummary> {
        let guard = self.state.read().await;
        let mut items: Vec<WorkspaceSummary> = guard
            .workspaces
            .values()
            .map(|w| WorkspaceSummary {
                id: w.id.clone(),
                name: w.profile.name.clone(),
                industry: w.profile.industry.clone(),
                monthly_revenue: w.profile.monthly_revenue,
                currency: w.profile.currency.clone(),
                health_score: w.audit.as_ref().map(|a| a.health_score),
                monthly_waste_found: w.audit.as_ref().map(|a| a.monthly_waste_found),
                updated_at: w.updated_at,
            })
            .collect();
        items.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
        items
    }

    pub async fn workspace_count(&self) -> usize {
        self.state.read().await.workspaces.len()
    }

    pub async fn get_workspace(&self, id: &str) -> AppResult<Workspace> {
        let guard = self.state.read().await;
        guard
            .workspaces
            .get(id)
            .cloned()
            .ok_or_else(|| AppError::NotFound(id.to_string()))
    }

    pub async fn upsert_workspace(&self, workspace: Workspace) -> AppResult<Workspace> {
        {
            let mut guard = self.state.write().await;
            guard
                .workspaces
                .insert(workspace.id.clone(), workspace.clone());
        }
        self.persist().await?;
        Ok(workspace)
    }

    pub async fn delete_workspace(&self, id: &str) -> AppResult<()> {
        {
            let mut guard = self.state.write().await;
            if guard.workspaces.remove(id).is_none() {
                return Err(AppError::NotFound(id.to_string()));
            }
        }
        self.persist().await?;
        Ok(())
    }

    pub async fn get_llm_config(&self) -> LlmConfig {
        self.state.read().await.llm_config.clone()
    }

    pub async fn set_llm_config(&self, cfg: LlmConfig) -> AppResult<()> {
        {
            let mut guard = self.state.write().await;
            guard.llm_config = cfg;
        }
        self.persist().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::BusinessProfile;
    use chrono::Utc;

    #[tokio::test]
    async fn atomic_roundtrip_workspace_storage() {
        let temp_dir = std::env::temp_dir().join(format!("bizops_test_{}", uuid::Uuid::new_v4()));
        let store = Store::open(&temp_dir).await.expect("open store");

        let ws = Workspace {
            id: "ws-1".into(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            profile: BusinessProfile {
                name: "Test Co".into(),
                monthly_revenue: 1_000_000.0,
                ..Default::default()
            },
            audit: None,
            completed_task_ids: vec![],
            qa_history: vec![],
            csv_summary: None,
        };

        store.upsert_workspace(ws).await.expect("upsert");
        let reopened = Store::open(&temp_dir).await.expect("reopen");
        let loaded = reopened.get_workspace("ws-1").await.expect("get");
        assert_eq!(loaded.profile.name, "Test Co");
        assert_eq!(reopened.workspace_count().await, 1);

        let _ = tokio::fs::remove_dir_all(&temp_dir).await;
    }
}
