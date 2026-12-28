use crate::inference::Tool;
use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct AgentTelemetry {
    pub prompt_tokens: usize,
    pub completion_tokens: usize,
    pub total_tokens: usize,
    pub turns_taken: usize,
    pub projects_completed: usize,
    #[serde(default)]
    pub estimated_cost_usd: f64,
    #[serde(default)]
    pub last_active_at: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ScheduledTask {
    pub id: String,
    pub description: String,
    pub due_date: String,
    pub completed: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Agent {
    pub company_id: Option<String>,
    pub id: String,
    pub name: String,
    pub role: String,
    pub parent_id: Option<String>,
    pub system_prompt: String,
    pub tools: Vec<String>,
    pub model: Option<String>,
    pub provider: Option<String>,
    pub temperature: Option<f32>,
    pub telemetry: Option<AgentTelemetry>,
    pub scheduled_tasks: Option<Vec<ScheduledTask>>,
    pub pending_messages: Option<Vec<String>>,
    pub issue_triggers: Option<Vec<String>>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Project {
    pub company_id: Option<String>,
    pub id: String,
    pub title: String,
    pub description: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RepositoryConfig {
    pub provider: String,
    pub repo_url: String,
    pub access_token: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct IssueComment {
    pub author: String,
    pub content: String,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Issue {
    pub company_id: Option<String>,
    pub id: String,
    pub title: String,
    pub body: String,
    pub state: String,
    pub labels: Vec<String>,
    pub comments: Vec<IssueComment>,
    pub assignee: Option<String>,
}

/// Serializable snapshot of an entire company/team.
///
/// Used directly by:
/// - Browser demo (`localStorage` JSON serialization via `OrchestratorWasm::export_snapshot` / `import_snapshot`)
/// - Self-hosted & Cloudflare `workerd` Durable Objects (SQLite / JSON snapshot persistence)
/// - Local SDK / CLI runs (JSON file or `mem://` in-memory store)
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct CompanySnapshot {
    pub company_id: Option<String>,
    pub company_name: Option<String>,
    #[serde(default)]
    pub agents: Vec<Agent>,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub tools: Vec<Tool>,
    #[serde(default)]
    pub issues: Vec<Issue>,
    #[serde(default)]
    pub batch_jobs: Vec<crate::batch::BatchJobRecord>,
    #[serde(default)]
    pub messages: Vec<crate::messaging::AgentMessage>,
    pub repository: Option<RepositoryConfig>,
    pub settings: Option<serde_json::Value>,
}

/// Portable representation of company state without any database-engine lock-in.
///
/// Backed by in-memory state with optional JSON snapshot persistence on native targets,
/// and pure snapshot serialization on `wasm32` (for browser `localStorage` or `workerd`).
pub struct CompanyState {
    #[cfg(not(target_arch = "wasm32"))]
    storage_path: Option<PathBuf>,
    pub agents: Vec<Agent>,
    pub projects: Vec<Project>,
    pub tools: Vec<Tool>,
    pub issues: Vec<Issue>,
    pub batch_jobs: Vec<crate::batch::BatchJobRecord>,
    pub messages: Vec<crate::messaging::AgentMessage>,
    pub repository: Option<RepositoryConfig>,
    pub company_name: Option<String>,
    pub company_id: Option<String>,
    pub settings: Option<serde_json::Value>,
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_snapshot_path(db_path: &str, target_company: Option<&str>) -> Option<PathBuf> {
    if db_path.is_empty() || db_path == "mem://" || db_path.starts_with("indxdb://") {
        return None;
    }
    let cleaned = db_path
        .trim_start_matches("file://")
        .trim_start_matches("json://")
        .trim_start_matches("surrealkv://");
    let path = Path::new(cleaned);
    if path.extension().and_then(|e| e.to_str()) == Some("json") {
        Some(path.to_path_buf())
    } else {
        let filename = target_company
            .map(|c| format!("{}.json", c.trim_start_matches("company:")))
            .unwrap_or_else(|| "default_company.json".to_string());
        Some(path.join(filename))
    }
}

fn derive_repository(settings: Option<&serde_json::Value>) -> Option<RepositoryConfig> {
    settings.and_then(|s| {
        let token = s.get("githubToken").and_then(|v| v.as_str());
        let repo_url = s.get("githubRepoUrl").and_then(|v| v.as_str());
        if let (Some(t), Some(u)) = (token, repo_url) {
            if !t.is_empty() && !u.is_empty() {
                return Some(RepositoryConfig {
                    provider: "github".to_string(),
                    repo_url: u.to_string(),
                    access_token: t.to_string(),
                });
            }
        }
        None
    })
}

impl CompanyState {
    pub fn to_snapshot(&self) -> CompanySnapshot {
        CompanySnapshot {
            company_id: self.company_id.clone(),
            company_name: self.company_name.clone(),
            agents: self.agents.clone(),
            projects: self.projects.clone(),
            tools: self.tools.clone(),
            issues: self.issues.clone(),
            batch_jobs: self.batch_jobs.clone(),
            messages: self.messages.clone(),
            repository: self.repository.clone(),
            settings: self.settings.clone(),
        }
    }

    pub fn from_snapshot(snapshot: CompanySnapshot) -> Self {
        let repository = snapshot
            .repository
            .or_else(|| derive_repository(snapshot.settings.as_ref()));
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            storage_path: None,
            agents: snapshot.agents,
            projects: snapshot.projects,
            tools: snapshot.tools,
            issues: snapshot.issues,
            batch_jobs: snapshot.batch_jobs,
            messages: snapshot.messages,
            repository,
            company_name: snapshot.company_name,
            company_id: snapshot.company_id,
            settings: snapshot.settings,
        }
    }

    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(&self.to_snapshot()).map_err(|e| e.to_string())
    }

    pub fn from_json(raw: &str) -> Result<Self, String> {
        let snapshot: CompanySnapshot = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        Ok(Self::from_snapshot(snapshot))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn persist(&self) -> Result<(), String> {
        if let Some(ref path) = self.storage_path {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let payload = serde_json::to_string_pretty(&self.to_snapshot())
                .map_err(|e| e.to_string())?;
            std::fs::write(path, payload).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    fn persist(&self) -> Result<(), String> {
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub async fn init(
        db_path: &str,
        _token: Option<String>,
        target_company: Option<String>,
    ) -> Result<Self, String> {
        let storage_path = resolve_snapshot_path(db_path, target_company.as_deref());
        if let Some(ref path) = storage_path {
            if path.exists() {
                let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
                let mut state = Self::from_json(&raw)?;
                state.storage_path = storage_path;
                return Ok(state);
            }
        }

        Ok(Self {
            storage_path,
            agents: Vec::new(),
            projects: Vec::new(),
            tools: Vec::new(),
            issues: Vec::new(),
            batch_jobs: Vec::new(),
            messages: Vec::new(),
            repository: None,
            company_name: None,
            company_id: target_company.map(|c| c.trim_start_matches("company:").to_string()),
            settings: None,
        })
    }

    #[cfg(target_arch = "wasm32")]
    pub async fn init(
        _db_path: &str,
        _token: Option<String>,
        target_company: Option<String>,
    ) -> Result<Self, String> {
        Ok(Self {
            agents: Vec::new(),
            projects: Vec::new(),
            tools: Vec::new(),
            issues: Vec::new(),
            batch_jobs: Vec::new(),
            messages: Vec::new(),
            repository: None,
            company_name: None,
            company_id: target_company.map(|c| c.trim_start_matches("company:").to_string()),
            settings: None,
        })
    }

    pub async fn upsert_issue(&mut self, issue: Issue) -> Result<(), String> {
        self.issues.retain(|i| i.id != issue.id);
        self.issues.push(issue);
        self.persist()
    }

    pub async fn update_company_settings(&mut self, settings: serde_json::Value) -> Result<(), String> {
        let mut merged_settings = self.settings.clone().unwrap_or_else(|| serde_json::json!({}));
        if let (Some(existing), Some(updates)) = (merged_settings.as_object_mut(), settings.as_object()) {
            existing.extend(updates.clone());
        } else {
            merged_settings = settings;
        }

        self.repository = derive_repository(Some(&merged_settings)).or_else(|| self.repository.clone());
        self.settings = Some(merged_settings);
        self.persist()
    }

    pub async fn set_company_name(&mut self, name: String) -> Result<(), String> {
        if self.company_id.is_none() {
            self.company_id = Some(format!("company_{}", uuid::Uuid::new_v4().simple()));
        }
        for a in self.agents.iter_mut() {
            a.company_id = self.company_id.clone();
        }
        for p in self.projects.iter_mut() {
            p.company_id = self.company_id.clone();
        }
        for t in self.tools.iter_mut() {
            t.company_id = self.company_id.clone();
        }
        self.company_name = Some(name);
        self.persist()
    }

    pub async fn delete_company(&mut self, id: &str) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(ref path) = self.storage_path {
            if let Some(parent) = path.parent() {
                let candidate = parent.join(format!("{}.json", id.trim_start_matches("company:")));
                if candidate.exists() {
                    let _ = std::fs::remove_file(candidate);
                }
            }
            if path.exists() && self.company_id.as_deref() == Some(id.trim_start_matches("company:")) {
                let _ = std::fs::remove_file(path);
            }
        }
        let _ = id;
        self.agents.clear();
        self.projects.clear();
        self.tools.clear();
        self.issues.clear();
        self.batch_jobs.clear();
        self.messages.clear();
        self.company_name = None;
        self.company_id = None;
        self.settings = None;
        Ok(())
    }

    // --- Agents ---

    pub async fn add_agent(&mut self, mut agent: Agent) -> Result<(), String> {
        let id = agent.id.replace("agent:", "");
        agent.company_id = self.company_id.clone();

        if self.agents.is_empty() {
            agent.parent_id = None;
        } else if agent.parent_id.is_none() {
            for a in self.agents.iter_mut() {
                if a.parent_id.is_none() {
                    a.parent_id = Some(id.clone());
                }
            }
        }

        self.agents.push(agent);
        self.persist()
    }

    pub async fn update_agent(&mut self, id: &str, new_agent: Agent) -> Result<(), String> {
        let target_id = id.replace("agent:", "");
        let was_root = self
            .agents
            .iter()
            .find(|a| a.id.replace("agent:", "") == target_id)
            .map(|a| a.parent_id.is_none())
            .unwrap_or(false);

        if new_agent.parent_id.is_none() {
            for a in self.agents.iter_mut() {
                if a.id.replace("agent:", "") != target_id && a.parent_id.is_none() {
                    a.parent_id = Some(target_id.clone());
                }
            }
        } else if was_root {
            let manager_id = new_agent.parent_id.as_ref().unwrap().clone();
            for a in self.agents.iter_mut() {
                if a.id.replace("agent:", "") == manager_id.replace("agent:", "") {
                    a.parent_id = None;
                }
            }
        }

        if let Some(idx) = self
            .agents
            .iter()
            .position(|a| a.id.replace("agent:", "") == target_id)
        {
            self.agents[idx] = new_agent;
        }

        self.persist()
    }

    pub async fn remove_agent(&mut self, id: &str) -> Result<(), String> {
        let target_id = id.replace("agent:", "");
        let is_root = self
            .agents
            .iter()
            .find(|a| a.id.replace("agent:", "") == target_id)
            .map(|a| a.parent_id.is_none())
            .unwrap_or(false);
        let parent_id = self
            .agents
            .iter()
            .find(|a| a.id.replace("agent:", "") == target_id)
            .and_then(|a| a.parent_id.clone());

        if is_root {
            let next_root = self
                .agents
                .iter()
                .find(|a| a.parent_id.as_deref().map(|s| s.replace("agent:", "")) == Some(target_id.clone()))
                .map(|a| a.id.clone());
            if let Some(new_root_id) = next_root {
                for a in self.agents.iter_mut() {
                    if a.id == new_root_id {
                        a.parent_id = None;
                    } else if a.parent_id.as_deref().map(|s| s.replace("agent:", "")) == Some(target_id.clone()) {
                        a.parent_id = Some(new_root_id.replace("agent:", ""));
                    }
                }
            }
        } else {
            for a in self.agents.iter_mut() {
                if a.parent_id.as_deref().map(|s| s.replace("agent:", "")) == Some(target_id.clone()) {
                    a.parent_id = parent_id.clone();
                }
            }
        }

        self.agents.retain(|a| a.id.replace("agent:", "") != target_id);
        self.persist()
    }

    // --- Projects ---

    pub async fn add_project(&mut self, project: Project) -> Result<(), String> {
        self.projects.push(project);
        self.persist()
    }

    // --- Tools ---

    pub async fn add_tool(&mut self, mut tool: Tool) -> Result<(), String> {
        tool.company_id = self.company_id.clone();
        self.tools.push(tool);
        self.persist()
    }

    pub async fn update_tool(&mut self, name: &str, new_tool: Tool) -> Result<(), String> {
        if let Some(idx) = self.tools.iter().position(|t| t.name == name) {
            self.tools[idx] = new_tool;
        }
        self.persist()
    }

    pub async fn remove_tool(&mut self, name: &str) -> Result<(), String> {
        self.tools.retain(|t| t.name != name);
        self.persist()
    }

    // --- Batch Jobs ---

    pub async fn add_batch_job(&mut self, mut job: crate::batch::BatchJobRecord) -> Result<(), String> {
        job.company_id = self.company_id.clone();
        self.batch_jobs.push(job);
        self.persist()
    }

    pub async fn update_batch_job(&mut self, mut job: crate::batch::BatchJobRecord) -> Result<(), String> {
        job.company_id = self.company_id.clone();
        if let Some(pos) = self.batch_jobs.iter().position(|j| j.id == job.id) {
            self.batch_jobs[pos] = job;
        } else {
            self.batch_jobs.push(job);
        }
        self.persist()
    }

    // --- Messages (Persisted Queue & Observability) ---

    pub async fn add_message(&mut self, mut message: crate::messaging::AgentMessage) -> Result<(), String> {
        message.company_id = self.company_id.clone();
        if let Some(pos) = self.messages.iter().position(|m| m.id == message.id) {
            self.messages[pos] = message;
        } else {
            self.messages.push(message);
        }
        self.persist()
    }

    pub async fn update_message_status(
        &mut self,
        id: &str,
        status: crate::messaging::MessageStatus,
        timestamp: i64,
    ) -> Result<(), String> {
        if let Some(msg) = self.messages.iter_mut().find(|m| m.id == id) {
            msg.apply_status(status, timestamp);
        }
        self.persist()
    }

    pub async fn attach_message_usage(
        &mut self,
        id: &str,
        usage: crate::messaging::TurnCostRecord,
    ) -> Result<(), String> {
        if let Some(msg) = self.messages.iter_mut().find(|m| m.id == id) {
            msg.usage = Some(usage);
        }
        self.persist()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn list_company_snapshots(db_path: &str) -> Vec<CompanySnapshot> {
    if db_path.is_empty() || db_path == "mem://" {
        return Vec::new();
    }
    let cleaned = db_path
        .trim_start_matches("file://")
        .trim_start_matches("json://")
        .trim_start_matches("surrealkv://");
    let base = Path::new(cleaned);
    let mut snapshots = Vec::new();

    if base.is_file() {
        if let Ok(raw) = std::fs::read_to_string(base) {
            if let Ok(snap) = serde_json::from_str::<CompanySnapshot>(&raw) {
                snapshots.push(snap);
            }
        }
        return snapshots;
    }

    if let Ok(entries) = std::fs::read_dir(base) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json")
                && path.file_name().and_then(|n| n.to_str()) != Some("users.json")
            {
                if let Ok(raw) = std::fs::read_to_string(&path) {
                    if let Ok(snap) = serde_json::from_str::<CompanySnapshot>(&raw) {
                        snapshots.push(snap);
                    }
                }
            }
        }
    }
    snapshots
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn get_companies(db_path: &str, _token: &str) -> Result<String, String> {
    let companies: Vec<serde_json::Value> = list_company_snapshots(db_path)
        .into_iter()
        .filter_map(|snap| {
            let id = snap.company_id?;
            Some(serde_json::json!({
                "id": id,
                "name": snap.company_name.unwrap_or_else(|| "Untitled Company".to_string()),
            }))
        })
        .collect();
    serde_json::to_string(&companies).map_err(|e| e.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn get_running_company_ids(db_path: &str) -> Result<String, String> {
    let ids: Vec<String> = list_company_snapshots(db_path)
        .into_iter()
        .filter(|snap| {
            snap.settings
                .as_ref()
                .and_then(|s| s.get("executionEnabled"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
        })
        .filter_map(|snap| snap.company_id)
        .collect();
    serde_json::to_string(&ids).map_err(|e| e.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn get_user_and_company_by_telegram_id(db_path: &str, chat_id: i64) -> Result<String, String> {
    let matched = list_company_snapshots(db_path).into_iter().find(|snap| {
        snap.settings
            .as_ref()
            .and_then(|s| s.get("telegramChatId"))
            .and_then(|v| v.as_i64())
            == Some(chat_id)
    });
    let result = matched.map(|snap| {
        serde_json::json!({
            "user_id": "local",
            "company_id": snap.company_id,
        })
    });
    serde_json::to_string(&result).map_err(|e| e.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn link_telegram_chat(_db_path: &str, _token: &str, _chat_id: i64) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_agent(id: &str, parent_id: Option<&str>) -> Agent {
        Agent {
            id: if id.contains(':') { id.to_string() } else { format!("agent:{}", id) },
            name: "Test Agent".to_string(),
            role: "Role".to_string(),
            parent_id: parent_id.map(|s| s.to_string()),
            system_prompt: "Prompt".to_string(),
            tools: vec![],
            model: None,
            provider: None,
            temperature: None,
            telemetry: None,
            scheduled_tasks: None,
            pending_messages: None,
            issue_triggers: None,
            company_id: None,
        }
    }

    async fn create_state() -> CompanyState {
        CompanyState::init("mem://", None, None).await.unwrap()
    }

    #[tokio::test]
    async fn test_first_agent_is_root() {
        let mut state = create_state().await;
        let agent1 = create_agent("agent1", Some("some_parent"));
        state.add_agent(agent1).await.unwrap();
        assert_eq!(state.agents.len(), 1);
        assert_eq!(state.agents[0].parent_id, None);
    }

    #[tokio::test]
    async fn test_add_second_root_swaps_first() {
        let mut state = create_state().await;
        state.add_agent(create_agent("agent1", None)).await.unwrap();
        state.add_agent(create_agent("agent2", None)).await.unwrap();
        assert_eq!(state.agents.len(), 2);

        let agent1 = state.agents.iter().find(|a| a.id == "agent:agent1").unwrap();
        let agent2 = state.agents.iter().find(|a| a.id == "agent:agent2").unwrap();
        assert_eq!(agent2.parent_id, None);
        assert_eq!(agent1.parent_id, Some("agent2".to_string()));
    }

    #[tokio::test]
    async fn test_update_agent_to_root_swaps_current_root() {
        let mut state = create_state().await;
        state.add_agent(create_agent("root", None)).await.unwrap();
        state.add_agent(create_agent("child", Some("root"))).await.unwrap();

        let updated_child = create_agent("child", None);
        state.update_agent("child", updated_child).await.unwrap();

        let old_root = state.agents.iter().find(|a| a.id == "agent:root").unwrap();
        let new_root = state.agents.iter().find(|a| a.id == "agent:child").unwrap();
        assert_eq!(new_root.parent_id, None);
        assert_eq!(old_root.parent_id, Some("child".to_string()));
    }

    #[tokio::test]
    async fn test_update_root_with_manager_promotes_manager() {
        let mut state = create_state().await;
        state.add_agent(create_agent("root", None)).await.unwrap();
        state.add_agent(create_agent("manager", Some("root"))).await.unwrap();

        let updated_root = create_agent("root", Some("manager"));
        state.update_agent("root", updated_root).await.unwrap();

        let old_root = state.agents.iter().find(|a| a.id == "agent:root").unwrap();
        let new_root = state.agents.iter().find(|a| a.id == "agent:manager").unwrap();
        assert_eq!(new_root.parent_id, None);
        assert_eq!(old_root.parent_id, Some("manager".to_string()));
    }

    #[tokio::test]
    async fn test_remove_root_promotes_child() {
        let mut state = create_state().await;
        state.add_agent(create_agent("root", None)).await.unwrap();
        state.add_agent(create_agent("child1", Some("root"))).await.unwrap();
        state.add_agent(create_agent("child2", Some("root"))).await.unwrap();

        state.remove_agent("root").await.unwrap();
        assert_eq!(state.agents.len(), 2);

        let new_root = state.agents.iter().find(|a| a.parent_id.is_none()).unwrap();
        let other_child = state.agents.iter().find(|a| a.id != new_root.id).unwrap();
        assert_eq!(new_root.parent_id, None);
        assert_eq!(other_child.parent_id, Some(new_root.id.replace("agent:", "")));
    }

    #[tokio::test]
    async fn test_remove_intermediate_node_orphans_to_grandparent() {
        let mut state = create_state().await;
        state.add_agent(create_agent("root", None)).await.unwrap();
        state.add_agent(create_agent("middle", Some("root"))).await.unwrap();
        state.add_agent(create_agent("leaf", Some("middle"))).await.unwrap();

        state.remove_agent("middle").await.unwrap();
        assert_eq!(state.agents.len(), 2);

        let leaf = state.agents.iter().find(|a| a.id == "agent:leaf").unwrap();
        assert_eq!(leaf.parent_id, Some("root".to_string()));
    }

    #[tokio::test]
    async fn test_update_agent_fixes_missing_prefix() {
        let mut state = create_state().await;
        state.add_agent(create_agent("agent:some_bot", None)).await.unwrap();

        let mut updated = create_agent("agent:some_bot", None);
        updated.pending_messages = Some(vec!["hello".to_string()]);
        state.update_agent("some_bot", updated).await.unwrap();

        let agent = state.agents.iter().find(|a| a.id == "agent:some_bot").unwrap();
        assert_eq!(agent.pending_messages, Some(vec!["hello".to_string()]));
    }

    #[tokio::test]
    async fn test_snapshot_json_roundtrip_and_file_persistence() {
        let temp_dir = std::env::temp_dir().join(format!("actualised-state-test-{}", uuid::Uuid::new_v4().simple()));
        let dir_str = temp_dir.to_string_lossy().to_string();

        let mut state = CompanyState::init(&dir_str, None, Some("acme".to_string())).await.unwrap();
        state.set_company_name("Acme Corp".to_string()).await.unwrap();
        state.add_agent(create_agent("ceo", None)).await.unwrap();
        state.update_company_settings(serde_json::json!({ "executionEnabled": true })).await.unwrap();

        // JSON snapshot roundtrip (used by browser localStorage & Durable Objects)
        let json = state.to_json().unwrap();
        let restored = CompanyState::from_json(&json).unwrap();
        assert_eq!(restored.company_name.as_deref(), Some("Acme Corp"));
        assert_eq!(restored.agents.len(), 1);

        // File reload roundtrip
        let reloaded = CompanyState::init(&dir_str, None, Some("acme".to_string())).await.unwrap();
        assert_eq!(reloaded.company_name.as_deref(), Some("Acme Corp"));
        assert_eq!(reloaded.agents.len(), 1);

        // Running company discovery
        let running: Vec<String> = serde_json::from_str(&get_running_company_ids(&dir_str).await.unwrap()).unwrap();
        assert_eq!(running, vec!["acme".to_string()]);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn test_settings_updates_preserve_server_managed_fields() {
        let mut state = create_state().await;
        state.settings = Some(serde_json::json!({
            "executionEnabled": true,
            "telegramChatId": 123,
            "provider": "gemini"
        }));

        state.update_company_settings(serde_json::json!({ "provider": "openai" })).await.unwrap();

        assert_eq!(state.settings, Some(serde_json::json!({
            "executionEnabled": true,
            "telegramChatId": 123,
            "provider": "openai"
        })));
    }
}
