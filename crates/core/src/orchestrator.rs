use crate::state::{CompanyState, Project};
use crate::inference::{build_engine, InferenceConfig, InferenceEngine, InferenceResult, ToolCall};
use crate::memory::MemoryManager;
use crate::messaging::{
    build_org_chart_context, estimate_cost_usd, normalize_agent_id, AgentCostBreakdown,
    AgentMessage, CostSummary, DefaultMessageCoordinator, InMemoryMessageBus, MessageBus,
    MessageCoordinator, MessageFilter, MessageStatus, TurnCostRecord,
};
use crate::queue::{InferenceQueue, InferenceRequest, RateLimitConfig};
use crate::vcs::WorkspaceProvider;
use async_trait::async_trait;
use petgraph::graph::DiGraph;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait ToolExecutor: Send + Sync {
    async fn execute(&self, agent_id: &str, tool_call: &ToolCall) -> Result<String, String>;
}

const DEFAULT_USER_PROMPT: &str = "What actions will you take on your assigned tasks?";
/// How many past turns to keep per agent so the context view doesn't grow unbounded.
const MAX_HISTORY_TURNS: usize = 40;

fn send_message_tool() -> crate::inference::Tool {
    use serde_json::json;
    crate::inference::Tool {
        name: "send_message".to_string(),
        description: "Send a message, question, status update, or task handoff to ANY other agent in the company (or 'broadcast' to message all colleagues). Messages are queued on the company message bus and dispatched by the coordinator.".to_string(),
        parameters: json!({
            "type": "object",
            "properties": {
                "agent_id": { "type": "string", "description": "Target colleague's agent_id from the Company Organization directory, or 'broadcast'." },
                "message": { "type": "string", "description": "Message body, question, or task handoff." },
                "thread_id": { "type": "string", "description": "Optional thread ID to group related back-and-forth messages." },
                "channel": { "type": "string", "description": "Optional channel name (defaults to 'default')." }
            },
            "required": ["agent_id", "message"]
        }),
        company_id: None,
    }
}

fn root_admin_tools() -> Vec<crate::inference::Tool> {
    use serde_json::json;
    [
        ("inspect_company", "Inspect the company structure, team hierarchy (reporting lines and roles), what team members are actively working on (assigned tasks and status), projects, tools, and non-secret inference settings. WARNING: Repeat inspection is disallowed without an intervening action. Call this ONCE to assess state, then proceed with taking an action or assigning a task.", json!({ "type": "object", "properties": {} })),
        ("read_agent_memory", "Read a memory file belonging to any agent. WARNING: Re-reading the exact same memory file without an intervening action is disallowed.", json!({ "type": "object", "properties": { "agent_id": { "type": "string" }, "file_name": { "type": "string" } }, "required": ["agent_id", "file_name"] })),
        ("read_shared_file", "Read a company shared file. WARNING: Re-reading the exact same path without an intervening action is disallowed.", json!({ "type": "object", "properties": { "path": { "type": "string" } }, "required": ["path"] })),
        ("write_shared_file", "Create or update a company shared file.", json!({ "type": "object", "properties": { "path": { "type": "string" }, "content": { "type": "string" } }, "required": ["path", "content"] })),
        ("send_message", "Send a message, question, status update, or task handoff to ANY other agent in the company (or 'broadcast' to message all colleagues). Messages are queued on the company message bus and dispatched by the coordinator.", json!({ "type": "object", "properties": { "agent_id": { "type": "string" }, "message": { "type": "string" }, "thread_id": { "type": "string" }, "channel": { "type": "string" } }, "required": ["agent_id", "message"] })),
        ("start_company", "Enable continuous server-side company execution.", json!({ "type": "object", "properties": {} })),
        ("stop_company", "Pause continuous server-side company execution after this cycle.", json!({ "type": "object", "properties": {} })),
        ("update_inference_settings", "Update the inference provider and model. Existing credentials are preserved.", json!({ "type": "object", "properties": { "provider": { "type": "string", "enum": ["gemini", "openai", "anthropic", "doubleword"] }, "model": { "type": "string" }, "service_tier": { "type": "string" }, "base_url": { "type": "string" } }, "required": ["provider", "model"] })),
        ("create_agent", "Create a company agent.", json!({ "type": "object", "properties": { "id": { "type": "string" }, "name": { "type": "string" }, "role": { "type": "string" }, "system_prompt": { "type": "string" }, "parent_id": { "type": ["string", "null"] }, "tools": { "type": "array", "items": { "type": "string" } }, "model": { "type": "string" }, "provider": { "type": "string" }, "temperature": { "type": "number" } }, "required": ["id", "name", "role", "system_prompt", "tools"] })),
        ("create_tool", "Create or replace a tool declaration and optionally assign it to the root agent.", json!({ "type": "object", "properties": { "name": { "type": "string" }, "description": { "type": "string" }, "parameters": { "type": "object" }, "assign_to_root": { "type": "boolean" } }, "required": ["name", "description", "parameters"] })),
    ].into_iter().map(|(name, description, parameters)| crate::inference::Tool {
        name: name.to_string(),
        description: description.to_string(),
        parameters,
        company_id: None,
    }).collect()
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ConversationTurn {
    /// "operator" for messages queued via the UI, "agent" for inference responses.
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AgentContext {
    pub history: Vec<ConversationTurn>,
    pub pending_messages: Vec<String>,
}

impl AgentContext {
    fn push_turn(&mut self, role: &str, content: String) {
        self.history.push(ConversationTurn { role: role.to_string(), content });
        if self.history.len() > MAX_HISTORY_TURNS {
            let overflow = self.history.len() - MAX_HISTORY_TURNS;
            self.history.drain(0..overflow);
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AgentInspectionTracker {
    pub inspected_tools: HashSet<String>,
    pub inspected_memories: HashSet<(String, String)>,
    pub inspected_shared_files: HashSet<String>,
}

impl AgentInspectionTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.inspected_tools.clear();
        self.inspected_memories.clear();
        self.inspected_shared_files.clear();
    }
}

pub struct Orchestrator {
    pub state: CompanyState,
    pub task_graph: DiGraph<String, ()>,
    pub inference: Arc<dyn InferenceEngine>,
    pub memory: MemoryManager,
    pub rate_limit: RateLimitConfig,
    pub agent_contexts: HashMap<String, AgentContext>,
    pub tool_executor: Option<Arc<dyn ToolExecutor>>,
    pub inspection_trackers: HashMap<String, AgentInspectionTracker>,
    pub workspace: Option<Arc<dyn WorkspaceProvider>>,
    pub message_bus: Arc<dyn MessageBus>,
    pub coordinator: Arc<dyn MessageCoordinator>,
    active_message_ids: HashMap<String, Vec<String>>,
}

impl Orchestrator {
    pub fn new(state: CompanyState, memory: MemoryManager) -> Self {
        let settings = state.settings.as_ref();
        let default_inference = build_engine(&InferenceConfig {
            provider: settings.and_then(|value| value.get("provider")).and_then(|value| value.as_str()).unwrap_or("gemini").to_string(),
            model: settings.and_then(|value| value.get("model")).and_then(|value| value.as_str()).unwrap_or_default().to_string(),
            service_tier: settings.and_then(|value| value.get("serviceTier")).and_then(|value| value.as_str()).map(str::to_string),
            api_key: settings.and_then(|value| value.get("apiKey")).and_then(|value| value.as_str()).unwrap_or_default().to_string(),
            base_url: settings.and_then(|value| value.get("baseUrl")).and_then(|value| value.as_str()).map(str::to_string),
            temperature: settings.and_then(|value| value.get("temperature")).and_then(|value| value.as_f64()).map(|f| f as f32),
            telegram_bot_token: None,
        });
        let initial_bus = Arc::new(InMemoryMessageBus::from_messages(state.messages.clone()));

        Self {
            state,
            task_graph: DiGraph::new(),
            inference: Arc::from(default_inference),
            memory,
            rate_limit: RateLimitConfig::default(),
            agent_contexts: HashMap::new(),
            tool_executor: None,
            inspection_trackers: HashMap::new(),
            workspace: None,
            message_bus: initial_bus,
            coordinator: Arc::new(DefaultMessageCoordinator::new()),
            active_message_ids: HashMap::new(),
        }
    }

    pub fn reset_inspection_tracker(&mut self, agent_id: &str) {
        if let Some(tracker) = self.inspection_trackers.get_mut(agent_id) {
            tracker.reset();
        }
    }

    pub fn get_inspection_tracker(&self, agent_id: &str) -> Option<&AgentInspectionTracker> {
        self.inspection_trackers.get(agent_id)
    }

    pub fn set_inference(&mut self, engine: Box<dyn InferenceEngine>) {
        self.inference = Arc::from(engine);
    }

    pub fn set_rate_limit(&mut self, rate_limit: RateLimitConfig) {
        self.rate_limit = rate_limit;
    }

    pub fn set_tool_executor(&mut self, executor: Arc<dyn ToolExecutor>) {
        self.tool_executor = Some(executor);
    }

    pub fn set_workspace(&mut self, workspace: Arc<dyn WorkspaceProvider>) {
        self.workspace = Some(workspace);
    }

    pub fn set_message_bus(&mut self, bus: Arc<dyn MessageBus>) {
        self.message_bus = bus;
    }

    pub fn set_coordinator(&mut self, coordinator: Arc<dyn MessageCoordinator>) {
        self.coordinator = coordinator;
    }

    fn resolve_agent_provider_and_model(&self, agent: &crate::state::Agent) -> (String, String) {
        let settings = self.state.settings.as_ref();
        let default_provider = settings
            .and_then(|v| v.get("provider"))
            .and_then(|v| v.as_str())
            .unwrap_or("gemini");
        let default_model = settings
            .and_then(|v| v.get("model"))
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        (
            agent.provider.as_deref().unwrap_or(default_provider).to_string(),
            agent.model.as_deref().unwrap_or(default_model).to_string(),
        )
    }

    pub fn engine_for_agent(&self, agent: &crate::state::Agent) -> Arc<dyn InferenceEngine> {
        if agent.provider.is_none() && agent.model.is_none() && agent.temperature.is_none() {
            return Arc::clone(&self.inference);
        }

        let settings = self.state.settings.as_ref();
        let default_provider = settings.and_then(|v| v.get("provider")).and_then(|v| v.as_str()).unwrap_or("gemini");
        let default_model = settings.and_then(|v| v.get("model")).and_then(|v| v.as_str()).unwrap_or_default();
        let default_api_key = settings.and_then(|v| v.get("apiKey")).and_then(|v| v.as_str()).unwrap_or_default();
        let default_base_url = settings.and_then(|v| v.get("baseUrl")).and_then(|v| v.as_str()).map(str::to_string);

        let provider = agent.provider.as_deref().unwrap_or(default_provider).to_string();
        let model = agent.model.as_deref().unwrap_or(default_model).to_string();
        let base_url = default_base_url;
        let temperature = agent.temperature;

        Arc::from(build_engine(&InferenceConfig {
            provider,
            model,
            service_tier: settings.and_then(|v| v.get("serviceTier")).and_then(|v| v.as_str()).map(str::to_string),
            api_key: default_api_key.to_string(),
            base_url,
            temperature,
            telegram_bot_token: None,
        }))
    }

    /// Appends a message directly into an agent's pending inbox (used by the coordinator
    /// and internal tool feedback).
    async fn deliver_to_agent_inbox(&mut self, agent_id: &str, message: String) -> Result<(), String> {
        let target_id = normalize_agent_id(agent_id);
        if let Some(agent) = self.state.agents.iter().find(|a| normalize_agent_id(&a.id) == target_id).cloned() {
            let mut updated_agent = agent.clone();
            let mut pending = updated_agent.pending_messages.unwrap_or_default();
            pending.push(message);
            updated_agent.pending_messages = Some(pending);
            self.state.update_agent(&agent.id, updated_agent).await?;
            Ok(())
        } else {
            Err(format!("Agent '{}' not found", target_id))
        }
    }

    /// Enqueues a message onto the pluggable `MessageBus` and persists it to SurrealDB.
    /// Any agent (or the human operator) can address any other agent without hierarchy restrictions.
    pub async fn send_agent_message(
        &mut self,
        from_agent_id: &str,
        to_agent_id: &str,
        content: String,
        channel: Option<String>,
        thread_id: Option<String>,
    ) -> Result<AgentMessage, String> {
        let target_norm = normalize_agent_id(to_agent_id);
        if target_norm != "broadcast" && target_norm != "all" {
            let exists = self
                .state
                .agents
                .iter()
                .any(|a| normalize_agent_id(&a.id) == target_norm);
            if !exists {
                return Err(format!("Agent '{}' not found", target_norm));
            }
        }

        let mut msg = AgentMessage::new(from_agent_id, target_norm, content)
            .with_company_id(self.state.company_id.clone())
            .with_thread_id(thread_id);
        if let Some(ch) = channel {
            if !ch.trim().is_empty() {
                msg = msg.with_channel(ch);
            }
        }

        let enqueued = self.message_bus.enqueue(msg).await?;
        self.state.add_message(enqueued.clone()).await?;
        Ok(enqueued)
    }

    /// Invokes the configured `MessageCoordinator` to read queued messages from the `MessageBus`
    /// and route them into target worker agents' inboxes.
    pub async fn dispatch_queued_messages(&mut self) -> Result<usize, String> {
        let deliveries = self
            .coordinator
            .dispatch_pending(self.message_bus.as_ref(), &self.state.agents)
            .await?;
        let now = chrono::Utc::now().timestamp();
        let count = deliveries.len();

        for delivery in deliveries {
            self.deliver_to_agent_inbox(&delivery.to_agent_id, delivery.formatted_prompt)
                .await?;
            self.active_message_ids
                .entry(delivery.to_agent_id.clone())
                .or_default()
                .push(delivery.message_id.clone());
            let _ = self
                .state
                .update_message_status(&delivery.message_id, MessageStatus::Dispatched, now)
                .await;
        }

        Ok(count)
    }

    /// Lists persisted/queued messages matching the provided filter.
    pub async fn get_messages(&self, filter: MessageFilter) -> Result<Vec<AgentMessage>, String> {
        self.message_bus.list_messages(&filter).await
    }

    /// Computes company-wide token usage, estimated USD cost, and message queue observability stats.
    pub async fn get_cost_summary(&self) -> Result<CostSummary, String> {
        let messages = self.message_bus.list_messages(&MessageFilter::default()).await?;
        let mut summary = CostSummary {
            total_messages: messages.len(),
            ..Default::default()
        };

        for msg in &messages {
            match MessageStatus::parse(&msg.status) {
                Some(MessageStatus::Queued) => summary.queued_messages += 1,
                Some(MessageStatus::Dispatched) => summary.dispatched_messages += 1,
                Some(MessageStatus::Delivered) => summary.delivered_messages += 1,
                Some(MessageStatus::Completed) => summary.completed_messages += 1,
                Some(MessageStatus::Failed) => summary.failed_messages += 1,
                None => {}
            }
        }

        for agent in &self.state.agents {
            let tel = agent.telemetry.clone().unwrap_or_default();
            summary.total_prompt_tokens += tel.prompt_tokens;
            summary.total_completion_tokens += tel.completion_tokens;
            summary.total_tokens += tel.total_tokens;
            summary.total_turns += tel.turns_taken;
            summary.total_estimated_cost_usd += tel.estimated_cost_usd;
            summary.by_agent.push(AgentCostBreakdown {
                agent_id: normalize_agent_id(&agent.id),
                agent_name: agent.name.clone(),
                role: agent.role.clone(),
                prompt_tokens: tel.prompt_tokens,
                completion_tokens: tel.completion_tokens,
                total_tokens: tel.total_tokens,
                turns_taken: tel.turns_taken,
                estimated_cost_usd: tel.estimated_cost_usd,
                last_active_at: tel.last_active_at,
            });
        }

        Ok(summary)
    }

    /// Queues an operator message onto the message bus to be dispatched to an agent on the next cycle.
    pub async fn queue_message(&mut self, agent_id: &str, message: String) -> Result<(), String> {
        self.send_agent_message("operator", agent_id, message, None, None)
            .await
            .map(|_| ())
    }

    pub async fn poll_active_batch_jobs(&mut self) {
        let settings = self.state.settings.as_ref();
        let api_key = settings.and_then(|v| v.get("apiKey")).and_then(|v| v.as_str().map(|s| s.to_string()))
            .or_else(|| std::env::var("DOUBLEWORD_API_KEY").ok())
            .or_else(|| std::env::var("INFERENCE_API_KEY").ok())
            .unwrap_or_default();
        let base_url = settings.and_then(|v| v.get("baseUrl")).and_then(|v| v.as_str()).map(str::to_string);

        if api_key.is_empty() {
            return;
        }

        let client = crate::batch::DoublewordBatchClient::new(api_key, base_url);
        let active_jobs: Vec<_> = self.state.batch_jobs.iter()
            .filter(|j| j.status != "completed" && j.status != "failed" && j.status != "cancelled")
            .cloned()
            .collect();

        for mut job in active_jobs {
            match client.get_batch(&job.id).await {
                Ok(batch_resp) => {
                    let status = batch_resp.get("status").and_then(|v| v.as_str()).unwrap_or("unknown").to_string();
                    let output_file_id = batch_resp.get("output_file_id").and_then(|v| v.as_str()).map(str::to_string);
                    let error_file_id = batch_resp.get("error_file_id").and_then(|v| v.as_str()).map(str::to_string);

                    if let Some(req_counts) = batch_resp.get("request_counts") {
                        job.completed_requests = req_counts.get("completed").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                        job.failed_requests = req_counts.get("failed").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    }

                    job.status = status.clone();
                    job.output_file_id = output_file_id.clone();
                    job.error_file_id = error_file_id;

                    if status == "completed" {
                        job.completed_at = Some(chrono::Utc::now().timestamp());
                        println!("✅ Batch job {} completed! Downloading results...", job.id);

                        let mut results_summary = String::new();
                        if let Some(ref out_fid) = output_file_id {
                            if let Ok(content) = client.get_file_content(out_fid).await {
                                let lines: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();
                                results_summary = format!("Parsed {} output responses.", lines.len());

                                if let Some(ref dest) = job.destination_path {
                                    let _ = self.memory.write_shared(dest, &content);
                                }
                            }
                        }

                        let notif = format!(
                            "BATCH JOB NOTIFICATION: Your batch job {} has COMPLETED. {} Completed items: {}/{}. Output ready.",
                            job.id, results_summary, job.completed_requests, job.total_requests
                        );
                        let _ = self.send_agent_message("system", &job.requesting_agent_id, notif, None, None).await;
                    } else if status == "failed" || status == "expired" || status == "cancelled" {
                        job.completed_at = Some(chrono::Utc::now().timestamp());
                        println!("❌ Batch job {} {}", job.id, status);
                        let notif = format!("BATCH JOB NOTIFICATION: Your batch job {} ended with status: {}.", job.id, status);
                        let _ = self.send_agent_message("system", &job.requesting_agent_id, notif, None, None).await;
                    }

                    let _ = self.state.update_batch_job(job).await;
                }
                Err(e) => {
                    println!("Failed to poll batch job {}: {}", job.id, e);
                }
            }
        }
    }

    pub fn get_agent_context(&self, agent_id: &str) -> AgentContext {
        let mut context = self.agent_contexts.get(agent_id).cloned().unwrap_or_default();
        context.pending_messages = self.state.agents.iter()
            .find(|agent| agent.id == agent_id)
            .and_then(|agent| agent.pending_messages.clone())
            .unwrap_or_default();
        context
    }

    pub fn get_agent_memory_tree(&self, agent_id: &str) -> Vec<crate::memory::MemoryNode> {
        self.memory.read_memory_tree(agent_id)
    }

    pub fn get_shared_tree(&self) -> Vec<crate::memory::MemoryNode> {
        self.memory.read_shared_tree()
    }

    async fn execute_root_admin_tool(&mut self, agent_id: &str, call: &ToolCall) -> Option<Result<String, String>> {
        if !root_admin_tools().iter().any(|tool| tool.name == call.name) {
            return None;
        }
        let agent_norm = normalize_agent_id(agent_id);
        let is_root = self.state.agents.iter().any(|agent| normalize_agent_id(&agent.id) == agent_norm && agent.parent_id.is_none());
        if !is_root && call.name != "read_shared_file" && call.name != "write_shared_file" && call.name != "send_message" {
            return Some(Err("Root administration tools are restricted to the root agent".to_string()));
        }

        let result = match call.name.as_str() {
            "inspect_company" => {
                let tracker = self.inspection_trackers.entry(agent_id.to_string()).or_default();
                if tracker.inspected_tools.contains("inspect_company") {
                    return Some(Err("Repeat inspection of 'inspect_company' is disallowed without an intervening action. You have already inspected the company state; proceed with taking an action or assigning a task.".to_string()));
                }
                tracker.inspected_tools.insert("inspect_company".to_string());

                let settings = self.state.settings.as_ref();
                serde_json::to_string(&serde_json::json!({
                    "name": self.state.company_name,
                    "agents": self.state.agents,
                    "projects": self.state.projects,
                    "tools": self.state.tools.iter().map(|tool| &tool.name).collect::<Vec<_>>(),
                    "inference": {
                        "provider": settings.and_then(|value| value.get("provider")),
                        "model": settings.and_then(|value| value.get("model")),
                        "serviceTier": settings.and_then(|value| value.get("serviceTier")),
                    },
                    "executionEnabled": settings.and_then(|value| value.get("executionEnabled")).and_then(|value| value.as_bool()).unwrap_or(false),
                })).map_err(|error| error.to_string())
            }
            "read_agent_memory" => {
                let target = call.args["agent_id"].as_str().ok_or_else(|| "agent_id is required".to_string());
                let file_name = call.args["file_name"].as_str().ok_or_else(|| "file_name is required".to_string());
                match (target, file_name) {
                    (Ok(target), Ok(file_name)) => {
                        let tracker = self.inspection_trackers.entry(agent_id.to_string()).or_default();
                        let key = (target.to_string(), file_name.to_string());
                        if tracker.inspected_memories.contains(&key) {
                            return Some(Err(format!(
                                "Repeat inspection of memory '{}/{}' is disallowed without an intervening action. You have already read this memory file; proceed with taking an action or assigning a task.",
                                target, file_name
                            )));
                        }
                        tracker.inspected_memories.insert(key);
                        self.memory.read_memory(target, file_name)
                    }
                    (Err(e), _) | (_, Err(e)) => Err(e),
                }
            }
            "read_shared_file" => {
                let path = call.args["path"].as_str().ok_or_else(|| "path is required".to_string());
                match path {
                    Ok(path) => {
                        let tracker = self.inspection_trackers.entry(agent_id.to_string()).or_default();
                        if tracker.inspected_shared_files.contains(path) {
                            return Some(Err(format!(
                                "Repeat inspection of shared file '{}' is disallowed without an intervening action. You have already read this file; proceed with taking an action or assigning a task.",
                                path
                            )));
                        }
                        tracker.inspected_shared_files.insert(path.to_string());
                        match self.memory.read_shared(path) {
                            Ok(content) => Ok(content),
                            Err(mem_err) => {
                                if let Some(ref ws) = self.workspace {
                                    ws.read_file(agent_id, path)
                                        .await
                                        .map_err(|e| format!("{} (and workspace: {})", mem_err, e))
                                } else {
                                    Err(mem_err)
                                }
                            }
                        }
                    }
                    Err(e) => Err(e),
                }
            }
            "write_shared_file" => {
                let path = call.args["path"].as_str().ok_or_else(|| "path is required".to_string());
                let content = call.args["content"].as_str().ok_or_else(|| "content is required".to_string());
                let res = match (path, content) {
                    (Ok(path), Ok(content)) => {
                        let mem_res = self.memory.write_shared(path, content).map_err(|error| error.to_string());
                        if let Some(ref ws) = self.workspace {
                            let _ = ws.write_file(agent_id, path, content, Some(&format!("Update shared file {}", path))).await;
                        }
                        mem_res.map(|_| format!("Updated shared file {}", path))
                    }
                    (Err(e), _) | (_, Err(e)) => Err(e),
                };
                if res.is_ok() {
                    self.reset_inspection_tracker(agent_id);
                }
                res
            }
            "send_message" => {
                let target_id = call.args["agent_id"].as_str().ok_or_else(|| "agent_id is required".to_string());
                let message = call.args["message"].as_str().ok_or_else(|| "message is required".to_string());
                let channel = call.args.get("channel").and_then(|v| v.as_str()).map(str::to_string);
                let thread_id = call.args.get("thread_id").and_then(|v| v.as_str()).map(str::to_string);
                let res = match (target_id, message) {
                    (Ok(target), Ok(msg)) => {
                        self.send_agent_message(agent_id, target, msg.to_string(), channel, thread_id)
                            .await
                            .map(|enqueued| format!(
                                "Message {} queued for {}. The coordinator will dispatch it on the next cycle.",
                                enqueued.id, enqueued.to_agent_id
                            ))
                    }
                    (Err(e), _) | (_, Err(e)) => Err(e),
                };
                if res.is_ok() {
                    self.reset_inspection_tracker(agent_id);
                }
                res
            }
            "start_company" | "stop_company" => {
                let enabled = call.name == "start_company";
                let res = self.state.update_company_settings(serde_json::json!({ "executionEnabled": enabled })).await
                    .map(|_| if enabled { "Company execution enabled" } else { "Company execution paused" }.to_string());
                if res.is_ok() {
                    self.reset_inspection_tracker(agent_id);
                }
                res
            }
            "update_inference_settings" => {
                let provider = call.args["provider"].as_str().ok_or_else(|| "provider is required".to_string());
                let model = call.args["model"].as_str().ok_or_else(|| "model is required".to_string());
                let res = match (provider, model) {
                    (Ok(provider), Ok(model)) => {
                        let mut update = serde_json::json!({ "provider": provider, "model": model });
                        if let Some(service_tier) = call.args["service_tier"].as_str() {
                            update["serviceTier"] = serde_json::json!(service_tier);
                        }
                        if let Some(base_url) = call.args.get("base_url").and_then(|v| v.as_str()) {
                            update["baseUrl"] = serde_json::json!(base_url);
                        }
                        self.state.update_company_settings(update).await.map(|_| {
                            let settings = self.state.settings.as_ref();
                            self.set_inference(build_engine(&InferenceConfig {
                                provider: provider.to_string(),
                                model: model.to_string(),
                                service_tier: settings.and_then(|value| value.get("serviceTier")).and_then(|value| value.as_str()).map(str::to_string),
                                api_key: settings.and_then(|value| value.get("apiKey")).and_then(|value| value.as_str()).unwrap_or_default().to_string(),
                                base_url: settings.and_then(|value| value.get("baseUrl")).and_then(|value| value.as_str()).map(str::to_string),
                                temperature: settings.and_then(|value| value.get("temperature")).and_then(|value| value.as_f64()).map(|f| f as f32),
                                telegram_bot_token: None,
                            }));
                            format!("Inference updated to {}/{}", provider, model)
                        })
                    }
                    (Err(error), _) | (_, Err(error)) => Err(error),
                };
                if res.is_ok() {
                    self.reset_inspection_tracker(agent_id);
                }
                res
            }
            "create_agent" => {
                let agent = serde_json::from_value::<crate::state::Agent>(serde_json::json!({
                    "id": call.args["id"],
                    "name": call.args["name"],
                    "role": call.args["role"],
                    "parent_id": call.args.get("parent_id").cloned().unwrap_or(serde_json::Value::Null),
                    "system_prompt": call.args["system_prompt"],
                    "tools": call.args["tools"],
                    "model": call.args.get("model").cloned().unwrap_or(serde_json::Value::Null),
                    "provider": call.args.get("provider").cloned().unwrap_or(serde_json::Value::Null),
                    "temperature": call.args.get("temperature").cloned().unwrap_or(serde_json::Value::Null),
                    "company_id": null,
                    "telemetry": null,
                    "scheduled_tasks": null,
                    "pending_messages": null,
                    "issue_triggers": null
                })).map_err(|error| error.to_string());
                let res = match agent {
                    Ok(agent) => {
                        let name = agent.name.clone();
                        self.state.add_agent(agent).await.map(|_| format!("Created agent {}", name))
                    }
                    Err(error) => Err(error),
                };
                if res.is_ok() {
                    self.reset_inspection_tracker(agent_id);
                }
                res
            }
            "create_tool" => {
                let tool = serde_json::from_value::<crate::inference::Tool>(serde_json::json!({
                    "name": call.args["name"],
                    "description": call.args["description"],
                    "parameters": call.args["parameters"],
                    "company_id": null
                })).map_err(|error| error.to_string());
                let res = match tool {
                    Ok(tool) => {
                        let name = tool.name.clone();
                        let mutation = if self.state.tools.iter().any(|existing| existing.name == name) {
                            self.state.update_tool(&name, tool).await
                        } else {
                            self.state.add_tool(tool).await
                        };
                        if mutation.is_ok() && call.args["assign_to_root"].as_bool().unwrap_or(false) {
                            if let Some(mut root) = self.state.agents.iter().find(|agent| agent.id == agent_id).cloned() {
                                if !root.tools.contains(&name) {
                                    root.tools.push(name.clone());
                                    if let Err(error) = self.state.update_agent(agent_id, root).await {
                                        return Some(Err(error));
                                    }
                                }
                            }
                        }
                        mutation.map(|_| format!("Created tool {}", name))
                    }
                    Err(error) => Err(error),
                };
                if res.is_ok() {
                    self.reset_inspection_tracker(agent_id);
                }
                res
            }
            _ => unreachable!(),
        };
        Some(result)
    }

    pub async fn run_cycle(&mut self) -> Result<(), String> {
        self.run().await
    }

    pub async fn run(&mut self) -> Result<(), String> {
        // Poll any active Doubleword batch jobs and inject completions
        self.poll_active_batch_jobs().await;

        // Coordinator reads queued messages from the MessageBus and routes them to worker inboxes
        if let Err(e) = self.dispatch_queued_messages().await {
            println!("Coordinator dispatch warning: {}", e);
        }

        println!("Orchestrator staging work to inference queue...");
        let queue = InferenceQueue::new(Arc::clone(&self.inference), self.rate_limit.clone());
        
        let agents = self.state.agents.clone();
        let mut requests = Vec::new();
        let cycle_start_ms = chrono::Utc::now().timestamp_millis();
        let cycle_start_sec = chrono::Utc::now().timestamp();

        for agent in &agents {
            println!("Staging work for agent: {} ({})", agent.name, agent.role);
            
            let mut defined_tools = Vec::new();
            for t_name in &agent.tools {
                if let Some(tool) = self.state.tools.iter().find(|t| &t.name == t_name) {
                    defined_tools.push(tool.clone());
                } else if t_name == "submit_batch_job" {
                    defined_tools.push(crate::inference::Tool {
                        name: "submit_batch_job".to_string(),
                        description: "Submit a bulk asynchronous batch inference job via JSONL to Doubleword.".to_string(),
                        parameters: serde_json::json!({
                            "type": "object",
                            "properties": {
                                "items": {
                                    "type": "array",
                                    "description": "List of prompt items to process in batch.",
                                    "items": {
                                        "type": "object",
                                        "properties": {
                                            "custom_id": { "type": "string" },
                                            "prompt": { "type": "string" },
                                            "system_prompt": { "type": "string" },
                                            "temperature": { "type": "number" }
                                        },
                                        "required": ["custom_id", "prompt"]
                                    }
                                },
                                "model": { "type": "string" },
                                "destination_path": { "type": "string" }
                            },
                            "required": ["items"]
                        }),
                        company_id: None,
                    });
                } else if t_name == "check_batch_status" {
                    defined_tools.push(crate::inference::Tool {
                        name: "check_batch_status".to_string(),
                        description: "Check status of a submitted batch job.".to_string(),
                        parameters: serde_json::json!({
                            "type": "object",
                            "properties": {
                                "batch_id": { "type": "string" }
                            },
                            "required": ["batch_id"]
                        }),
                        company_id: None,
                    });
                }
            }
            // Every agent gets unrestricted agent-to-agent messaging via the message bus
            if !defined_tools.iter().any(|defined| defined.name == "send_message") {
                defined_tools.push(send_message_tool());
            }
            if agent.parent_id.is_none() {
                for tool in root_admin_tools() {
                    if !defined_tools.iter().any(|defined| defined.name == tool.name) {
                        defined_tools.push(tool);
                    }
                }
            }

            let pending = agent.pending_messages.clone().unwrap_or_default();
            
            // Prioritize overdue scheduled tasks
            let mut overdue_tasks = Vec::new();
            if let Some(tasks) = &agent.scheduled_tasks {
                for task in tasks {
                    if !task.completed {
                        if let Ok(due) = chrono::DateTime::parse_from_rfc3339(&task.due_date) {
                            if chrono::Utc::now() > due.with_timezone(&chrono::Utc) {
                                overdue_tasks.push(task.description.clone());
                            }
                        }
                    }
                }
            }

            let mut prompt_parts = Vec::new();
            
            if let Some(issue_triggers) = &agent.issue_triggers {
                if !issue_triggers.is_empty() {
                    let mut issues_context = String::new();
                    for issue_id in issue_triggers {
                        if let Some(issue) = self.state.issues.iter().find(|i| &i.id == issue_id) {
                            issues_context.push_str(&format!("\nIssue [{}]: {}\nState: {}\nBody: {}\n", issue.id, issue.title, issue.state, issue.body));
                            if !issue.comments.is_empty() {
                                issues_context.push_str("Comments:\n");
                                for comment in &issue.comments {
                                    issues_context.push_str(&format!("- {}: {}\n", comment.author, comment.content));
                                }
                            }
                        }
                    }
                    if !issues_context.is_empty() {
                        prompt_parts.push(format!("FOCUS: You are currently working on GitHub issues. Use your tools to investigate, plan, and resolve them.\n\nYou have been triggered to resolve the following issues:\n{}", issues_context));
                    }
                }
            }

            if !overdue_tasks.is_empty() {
                prompt_parts.push(format!("URGENT: You have the following scheduled tasks that are OVERDUE and must be prioritized:\n{}", overdue_tasks.join("\n")));
            }
            if !pending.is_empty() {
                prompt_parts.push(format!("Operator messages for this turn:\n{}", pending.iter().map(|m| format!("- {}", m)).collect::<Vec<_>>().join("\n")));
            }
            
            let user_prompt = if prompt_parts.is_empty() {
                DEFAULT_USER_PROMPT.to_string()
            } else {
                format!("{}\n\n{}", prompt_parts.join("\n\n"), DEFAULT_USER_PROMPT)
            };

            let context = self.agent_contexts.entry(agent.id.clone()).or_default();
            for message in &pending {
                context.push_turn("operator", message.clone());
            }

            // Clear pending messages from state
            if !pending.is_empty() {
                let mut updated_agent = agent.clone();
                updated_agent.pending_messages = Some(Vec::new());
                let _ = self.state.update_agent(&agent.id, updated_agent).await;
            }

            let has_issues = agent.issue_triggers.as_ref().map_or(false, |triggers| !triggers.is_empty());

            // If an agent has no new inputs (no messages, no tasks, no issue triggers), it should rest.
            // This prevents idle agents (including root agents) from running in an infinite loop and burning tokens.
            if pending.is_empty() && overdue_tasks.is_empty() && !has_issues {
                continue;
            }

            // Mark dispatched messages for this agent as Delivered (task started)
            let agent_norm = normalize_agent_id(&agent.id);
            if let Some(msg_ids) = self.active_message_ids.get(&agent_norm).cloned() {
                for msg_id in msg_ids {
                    let _ = self.message_bus.update_status(&msg_id, MessageStatus::Delivered, cycle_start_sec).await;
                    let _ = self.state.update_message_status(&msg_id, MessageStatus::Delivered, cycle_start_sec).await;
                }
            }

            let mut final_system_prompt = agent.system_prompt.clone();

            // Inject company org chart as initial context (ownership & directory, not a messaging restriction)
            let org_chart = build_org_chart_context(&agents, &agent.id);
            if !org_chart.is_empty() {
                final_system_prompt.push_str("\n\n");
                final_system_prompt.push_str(&org_chart);
            }
            
            final_system_prompt.push_str("\n\n=== Tool Usage & Anti-Loop Rules ===\nInspection tools (such as 'inspect_company', 'read_agent_memory', 'read_shared_file', and 'read_memory') cannot be called repeatedly without an intervening action call. You may inspect company state or read a memory/shared file once, but you must take a concrete action (e.g. 'send_message', 'write_shared_file', 'create_agent', 'create_tool', or another action tool) before calling the same inspection tool again. Repeat inspections without an intervening action will be rejected.");

            // INJECT MEMORY INDEX for long-term retention & caching efficiency
            if let Ok(index_content) = self.memory.read_memory(&agent.id, "index.md") {
                final_system_prompt = format!("{}

=== Core Memory (index.md) ===
{}", final_system_prompt, index_content);
            }
            
            let engine_override = if agent.provider.is_some() || agent.model.is_some() || agent.temperature.is_some() {
                Some(self.engine_for_agent(agent))
            } else {
                None
            };

            requests.push(InferenceRequest {
                agent_id: agent.id.clone(),
                system_prompt: final_system_prompt,
                user_prompt,
                tools: defined_tools,
                engine_override,
            });
        }

        println!("Executing {} batched requests in parallel...", requests.len());
        let (responses, stats) = queue.process_batch(requests).await;

        println!("\n--- Inference Queue Stats ---");
        println!("Total Requests: {}", stats.total_requests);
        println!("Total Tokens: {}", stats.total_tokens);
        println!("Prompt Tokens: {}", stats.total_prompt_tokens);
        println!("Completion Tokens: {}", stats.total_completion_tokens);
        println!("Elapsed Time: {:.2}s", stats.elapsed_time_sec);
        println!("Tokens/sec: {:.2}", stats.tokens_per_sec);
        println!("-----------------------------\n");

        let mut errors = Vec::new();
        let cycle_end_ms = chrono::Utc::now().timestamp_millis();
        let cycle_end_sec = chrono::Utc::now().timestamp();
        let duration_ms = (cycle_end_ms - cycle_start_ms).max(0) as u64;
        let custom_pricing = self.state.settings.as_ref().and_then(|s| s.get("modelPricing")).cloned();

        for (agent_id, response) in responses {
            let agent_norm = normalize_agent_id(&agent_id);
            let completed_msg_ids = self.active_message_ids.remove(&agent_norm).unwrap_or_default();

            match response {
                Ok(res) => {
                    // Update telemetry and estimate USD cost
                    let mut turn_usage: Option<TurnCostRecord> = None;
                    if let Some(agent) = self.state.agents.iter().find(|a| a.id == agent_id).cloned() {
                        let (provider, model) = self.resolve_agent_provider_and_model(&agent);
                        let cost = estimate_cost_usd(
                            &provider,
                            &model,
                            res.stats.prompt_tokens,
                            res.stats.completion_tokens,
                            custom_pricing.as_ref(),
                        );
                        turn_usage = Some(TurnCostRecord {
                            provider,
                            model,
                            prompt_tokens: res.stats.prompt_tokens,
                            completion_tokens: res.stats.completion_tokens,
                            total_tokens: res.stats.total_tokens,
                            estimated_cost_usd: cost,
                            duration_ms,
                        });

                        let mut updated_agent = agent.clone();
                        let mut tel = updated_agent.telemetry.unwrap_or_default();
                        tel.prompt_tokens += res.stats.prompt_tokens;
                        tel.completion_tokens += res.stats.completion_tokens;
                        tel.total_tokens += res.stats.total_tokens;
                        tel.turns_taken += 1;
                        tel.estimated_cost_usd += cost;
                        tel.last_active_at = Some(cycle_end_sec);
                        updated_agent.telemetry = Some(tel);
                        let _ = self.state.update_agent(&agent_id, updated_agent).await;
                    }

                    for msg_id in completed_msg_ids {
                        let _ = self.message_bus.update_status(&msg_id, MessageStatus::Completed, cycle_end_sec).await;
                        let _ = self.state.update_message_status(&msg_id, MessageStatus::Completed, cycle_end_sec).await;
                        if let Some(ref usage) = turn_usage {
                            let _ = self.message_bus.attach_usage(&msg_id, usage.clone()).await;
                            let _ = self.state.attach_message_usage(&msg_id, usage.clone()).await;
                        }
                    }

                    match &res.result {
                        InferenceResult::Text(text) => {
                            println!("Agent {} Response (Text): {}", agent_id, text);
                            self.agent_contexts.entry(agent_id.clone()).or_default().push_turn("agent", text.clone());
                        }
                        InferenceResult::ToolCalls(calls) => {
                            let summary = format!("Called tools: {}", calls.iter().map(|c| c.name.clone()).collect::<Vec<_>>().join(", "));
                            self.agent_contexts.entry(agent_id.clone()).or_default().push_turn("agent", summary);
                            for call in calls {
                                println!("Agent {} called tool: {}", agent_id, call.name);
                                if let Some(result) = self.execute_root_admin_tool(&agent_id, call).await {
                                    let message = result.unwrap_or_else(|error| format!("Tool {} failed: {}", call.name, error));
                                    let _ = self.deliver_to_agent_inbox(&agent_id, message).await;
                                } else if call.name == "read_file" || call.name == "read_project_file" {
                                    let path = call.args["path"].as_str().unwrap_or_default();
                                    let tracker = self.inspection_trackers.entry(agent_id.clone()).or_default();
                                    let msg = if tracker.inspected_shared_files.contains(path) {
                                        format!(
                                            "Repeat inspection of file '{}' is disallowed without an intervening action. You have already read this file; proceed with taking an action or assigning a task.",
                                            path
                                        )
                                    } else {
                                        tracker.inspected_shared_files.insert(path.to_string());
                                        if let Some(ref ws) = self.workspace {
                                            match ws.read_file(&agent_id, path).await {
                                                Ok(content) => format!("File {} content:\n{}", path, content),
                                                Err(e) => match self.memory.read_shared(path) {
                                                    Ok(content) => format!("File {} content:\n{}", path, content),
                                                    Err(_) => format!("Failed to read file: {}", e),
                                                },
                                            }
                                        } else {
                                            match self.memory.read_shared(path) {
                                                Ok(content) => format!("File {} content:\n{}", path, content),
                                                Err(_) => "No workspace provider configured and file not in memory.".to_string(),
                                            }
                                        }
                                    };
                                    let _ = self.deliver_to_agent_inbox(&agent_id, msg).await;
                                } else if call.name == "write_file" || call.name == "write_project_file" {
                                    let path = call.args["path"].as_str().unwrap_or_default();
                                    let content = call.args["content"].as_str().unwrap_or_default();
                                    let commit_msg = call.args.get("message")
                                        .or_else(|| call.args.get("commit_message"))
                                        .and_then(|v| v.as_str());
                                    let msg = if let Some(ref ws) = self.workspace {
                                        match ws.write_file(&agent_id, path, content, commit_msg).await {
                                            Ok(_) => {
                                                let _ = self.memory.write_shared(path, content);
                                                self.reset_inspection_tracker(&agent_id);
                                                format!("Successfully wrote and committed {}.", path)
                                            }
                                            Err(e) => format!("Failed to write file: {}", e),
                                        }
                                    } else {
                                        match self.memory.write_shared(path, content) {
                                            Ok(_) => {
                                                self.reset_inspection_tracker(&agent_id);
                                                format!("Successfully wrote {} to memory (no workspace attached).", path)
                                            }
                                            Err(e) => format!("Failed to write file to memory: {}", e),
                                        }
                                    };
                                    let _ = self.deliver_to_agent_inbox(&agent_id, msg).await;
                                } else if call.name == "list_files" || call.name == "list_directory" || call.name == "list_dir" {
                                    let path = call.args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
                                    let msg = if let Some(ref ws) = self.workspace {
                                        match ws.list_directory(&agent_id, path).await {
                                            Ok(files) => format!("Entries in '{}':\n{}", path, files.join("\n")),
                                            Err(e) => format!("Failed to list directory: {}", e),
                                        }
                                    } else {
                                        "No workspace provider configured.".to_string()
                                    };
                                    let _ = self.deliver_to_agent_inbox(&agent_id, msg).await;
                                } else if call.name == "create_sub_project" {
                                    let title = call.args["title"].as_str().unwrap_or_default().to_string();
                                    let description = call.args["description"].as_str().unwrap_or_default().to_string();
                                    let project = Project {
                                        id: format!("proj_{}", uuid::Uuid::new_v4().simple()),
                                        title: title.clone(),
                                        description, company_id: None,
                                    };
                                    if let Err(e) = self.state.add_project(project).await {
                                        println!("Failed to create project: {}", e);
                                    } else {
                                        println!("Successfully created sub-project: {}", title);
                                        self.reset_inspection_tracker(&agent_id);
                                    }
                                } else if call.name == "write_memory" {
                                    let file_name = call.args["file_name"].as_str().unwrap_or("output.txt");
                                    let content = call.args["content"].as_str().unwrap_or_default();
                                    if let Err(e) = self.memory.write_memory(&agent_id, file_name, content) {
                                        println!("Failed to write memory: {}", e);
                                    } else {
                                        println!("Successfully wrote memory file: {}", file_name);
                                        self.reset_inspection_tracker(&agent_id);
                                    }
                                } else if call.name == "read_memory" {
                                    let file_name = call.args["file_name"].as_str().unwrap_or("index.md");
                                    let tracker = self.inspection_trackers.entry(agent_id.clone()).or_default();
                                    let key = (agent_id.clone(), file_name.to_string());
                                    let msg = if tracker.inspected_memories.contains(&key) {
                                        format!("Repeat inspection of memory '{}/{}' is disallowed without an intervening action. You have already read this memory file; proceed with taking an action or assigning a task.", agent_id, file_name)
                                    } else {
                                        tracker.inspected_memories.insert(key);
                                        match self.memory.read_memory(&agent_id, file_name) {
                                            Ok(content) => format!("Memory file {} content:\n{}", file_name, content),
                                            Err(e) => format!("Failed to read memory file: {}", e)
                                        }
                                    };
                                    let _ = self.deliver_to_agent_inbox(&agent_id, msg).await;
                                } else if call.name == "telegram_notify" {
                                    let message = call.args["message"].as_str().unwrap_or_default();
                                    
                                    #[cfg(not(target_arch = "wasm32"))]
                                    {
                                        let mut telegram_token = std::env::var("TELEGRAM_BOT_TOKEN").ok();
                                        let mut chat_id = std::env::var("TELEGRAM_CHAT_ID").ok();
                                        
                                        if let Some(settings) = &self.state.settings {
                                            if let Some(t) = settings.get("telegramBotToken").and_then(|v| v.as_str()) {
                                                telegram_token = Some(t.to_string());
                                            }
                                            if let Some(c) = settings.get("telegramChatId").and_then(|v| {
                                                if v.is_number() {
                                                    Some(v.to_string())
                                                } else {
                                                    v.as_str().map(|s| s.to_string())
                                                }
                                            }) {
                                                chat_id = Some(c);
                                            }
                                        }

                                        let dispatcher = crate::tools::notifications::NotificationDispatcher::new(telegram_token, chat_id);
                                        let msg = match dispatcher.send_notification(message).await {
                                            Ok(_) => {
                                                self.reset_inspection_tracker(&agent_id);
                                                "Successfully sent telegram notification.".to_string()
                                            },
                                            Err(e) => format!("Failed to send telegram notification: {}", e)
                                        };
                                        let _ = self.deliver_to_agent_inbox(&agent_id, msg).await;
                                    }
                                    #[cfg(target_arch = "wasm32")]
                                    {
                                        let _ = self.deliver_to_agent_inbox(&agent_id, "Telegram notifications are not supported in WASM sandbox.".to_string()).await;
                                    }
                                } else if call.name.starts_with("github_") {
                                    #[cfg(not(target_arch = "wasm32"))]
                                    {
                                        use crate::vcs::{VersionControl, IssueTracker};
                                        if let Some(repo) = &self.state.repository {
                                            if let Ok(gh) = crate::providers::github::GithubProvider::new(repo.repo_url.clone(), repo.access_token.clone()) {
                                                if call.name == "github_read_file" {
                                                    let path = call.args["path"].as_str().unwrap_or_default();
                                                    let msg = match gh.read_file(path).await {
                                                        Ok(content) => format!("File {} content:\n{}", path, content),
                                                        Err(e) => format!("Failed to read file: {}", e)
                                                    };
                                                    let _ = self.deliver_to_agent_inbox(&agent_id, msg).await;
                                                } else if call.name == "github_write_file" {
                                                    let path = call.args["path"].as_str().unwrap_or_default();
                                                    let content = call.args["content"].as_str().unwrap_or_default();
                                                    let message = call.args["message"].as_str().unwrap_or_default();
                                                    let msg = match gh.write_file(path, content, message).await {
                                                        Ok(_) => {
                                                            self.reset_inspection_tracker(&agent_id);
                                                            format!("Successfully wrote to {} and committed.", path)
                                                        },
                                                        Err(e) => format!("Failed to write file: {}", e)
                                                    };
                                                    let _ = self.deliver_to_agent_inbox(&agent_id, msg).await;
                                                } else if call.name == "github_comment_issue" {
                                                    let issue_id = call.args["issue_id"].as_str().unwrap_or_default();
                                                    let comment = call.args["comment"].as_str().unwrap_or_default();
                                                    let msg = match gh.add_comment(issue_id, comment).await {
                                                        Ok(_) => {
                                                            self.reset_inspection_tracker(&agent_id);
                                                            format!("Successfully commented on issue {}.", issue_id)
                                                        },
                                                        Err(e) => format!("Failed to comment: {}", e)
                                                    };
                                                    let _ = self.deliver_to_agent_inbox(&agent_id, msg).await;
                                                } else {
                                                    let _ = self.deliver_to_agent_inbox(&agent_id, format!("Unknown GitHub tool: {}", call.name)).await;
                                                }
                                            } else {
                                                let _ = self.deliver_to_agent_inbox(&agent_id, "Failed to initialize GitHub provider.".to_string()).await;
                                            }
                                        } else {
                                            let _ = self.deliver_to_agent_inbox(&agent_id, "No GitHub repository configured for this company.".to_string()).await;
                                        }
                                    }
                                    #[cfg(target_arch = "wasm32")]
                                    {
                                        let _ = self.deliver_to_agent_inbox(&agent_id, "GitHub tools are not supported in the WASM sandbox environment.".to_string()).await;
                                    }
                                } else if call.name == "submit_batch_job" {
                                    let items_val = call.args.get("items")
                                        .or_else(|| call.args.get("requests"))
                                        .or_else(|| call.args.get("tasks"));
                                    let items_vec: Option<Vec<serde_json::Value>> = match items_val {
                                        Some(serde_json::Value::Array(arr)) => Some(arr.clone()),
                                        Some(serde_json::Value::String(s)) => serde_json::from_str(s).ok(),
                                        _ => None,
                                    };
                                    let dest_path = call.args.get("destination_path").and_then(|v| v.as_str()).map(str::to_string);
                                    let model_override = call.args.get("model").and_then(|v| v.as_str());

                                    match items_vec {
                                        Some(items) if !items.is_empty() => {
                                            let settings = self.state.settings.as_ref();
                                            let api_key = settings.and_then(|v| v.get("apiKey")).and_then(|v| v.as_str().map(|s| s.to_string()))
                                                .or_else(|| std::env::var("DOUBLEWORD_API_KEY").ok())
                                                .or_else(|| std::env::var("INFERENCE_API_KEY").ok())
                                                .unwrap_or_default();
                                            let base_url = settings.and_then(|v| v.get("baseUrl")).and_then(|v| v.as_str()).map(str::to_string);

                                            let agent = self.state.agents.iter().find(|a| a.id == agent_id).cloned();
                                            let default_model = agent.as_ref().and_then(|a| a.model.as_deref())
                                                .or_else(|| settings.and_then(|v| v.get("model")).and_then(|v| v.as_str()))
                                                .unwrap_or("deepseek-ai/DeepSeek-V4.1-Flash");
                                            let target_model = model_override.unwrap_or(default_model);

                                            let client = crate::batch::DoublewordBatchClient::new(api_key, base_url);

                                            let mut jsonl_lines = Vec::new();
                                            for item in items {
                                                let custom_id = item.get("custom_id").and_then(|v| v.as_str()).unwrap_or("item");
                                                let prompt = item.get("prompt").and_then(|v| v.as_str()).unwrap_or_default();
                                                let sys_prompt = item.get("system_prompt").and_then(|v| v.as_str())
                                                    .or_else(|| agent.as_ref().map(|a| a.system_prompt.as_str()))
                                                    .unwrap_or("You are an AI assistant.");
                                                let temp = item.get("temperature").and_then(|v| v.as_f64()).map(|f| f as f32)
                                                    .or_else(|| agent.as_ref().and_then(|a| a.temperature));

                                                let line = crate::batch::build_chat_jsonl_line(custom_id, target_model, sys_prompt, prompt, temp);
                                                jsonl_lines.push(line);
                                            }

                                            let jsonl_content = jsonl_lines.join("\n");
                                            let total_count = jsonl_lines.len();

                                            let upload_res = client.upload_batch_jsonl(&jsonl_content, None).await;
                                            match upload_res {
                                                Ok(file_id) => {
                                                    match client.create_batch(&file_id, None).await {
                                                        Ok(batch_resp) => {
                                                            let batch_id = batch_resp.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
                                                            let job = crate::batch::BatchJobRecord {
                                                                id: batch_id.clone(),
                                                                company_id: self.state.company_id.clone(),
                                                                requesting_agent_id: agent_id.clone(),
                                                                input_file_id: file_id,
                                                                output_file_id: None,
                                                                error_file_id: None,
                                                                status: "validating".to_string(),
                                                                endpoint: "/v1/chat/completions".to_string(),
                                                                total_requests: total_count,
                                                                completed_requests: 0,
                                                                failed_requests: 0,
                                                                destination_path: dest_path,
                                                                created_at: chrono::Utc::now().timestamp(),
                                                                completed_at: None,
                                                            };
                                                            let _ = self.state.add_batch_job(job).await;
                                                            self.reset_inspection_tracker(&agent_id);
                                                            let msg = format!("Successfully submitted batch job {} with {} items to Doubleword. Status: validating.", batch_id, total_count);
                                                            let _ = self.deliver_to_agent_inbox(&agent_id, msg).await;
                                                        }
                                                        Err(e) => {
                                                            let _ = self.deliver_to_agent_inbox(&agent_id, format!("Failed to create batch job: {}", e)).await;
                                                        }
                                                    }
                                                }
                                                Err(e) => {
                                                    let _ = self.deliver_to_agent_inbox(&agent_id, format!("Failed to upload batch JSONL file: {}", e)).await;
                                                }
                                            }
                                        }
                                        _ => {
                                            println!("Agent {} submit_batch_job rejected args: {}", agent_id, call.args);
                                            let _ = self.deliver_to_agent_inbox(&agent_id, format!("submit_batch_job requires non-empty 'items' array, received: {}", call.args)).await;
                                        }
                                    }
                                } else if call.name == "check_batch_status" {
                                    let batch_id = call.args.get("batch_id").and_then(|v| v.as_str()).unwrap_or_default();
                                    if let Some(job) = self.state.batch_jobs.iter().find(|j| j.id == batch_id) {
                                        let msg = format!("Batch job {}: status={}, completed={}/{}", job.id, job.status, job.completed_requests, job.total_requests);
                                        let _ = self.deliver_to_agent_inbox(&agent_id, msg).await;
                                    } else {
                                        let _ = self.deliver_to_agent_inbox(&agent_id, format!("Batch job {} not found", batch_id)).await;
                                    }
                                } else {
                                    if let Some(ref executor) = self.tool_executor {
                                        let tool_start = std::time::Instant::now();
                                        println!("Dispatching custom tool {} for Agent {}...", call.name, agent_id);
                                        match executor.execute(&agent_id, call).await {
                                            Ok(res) => {
                                                println!("✅ Custom tool {} executed (took {:.2}s)", call.name, tool_start.elapsed().as_secs_f64());
                                                let _ = self.deliver_to_agent_inbox(&agent_id, res).await;
                                            },
                                            Err(e) => println!("❌ Custom tool {} failed (took {:.2}s): {}", call.name, tool_start.elapsed().as_secs_f64(), e),
                                        }
                                    } else {
                                        println!("Unknown tool: {}", call.name);
                                    }
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    println!("Inference Error for Agent {}: {}", agent_id, e);
                    for msg_id in completed_msg_ids {
                        let _ = self.message_bus.update_status(&msg_id, MessageStatus::Failed, cycle_end_sec).await;
                        let _ = self.state.update_message_status(&msg_id, MessageStatus::Failed, cycle_end_sec).await;
                    }
                    self.agent_contexts.entry(agent_id.clone()).or_default().push_turn("operator", format!("System Error during your last generation attempt: {}. Please try again.", e));
                    errors.push(e.clone());
                }
            }
        }

        println!("DFS/Batch Loop complete. Engine resting.");

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inference::{InferenceResponse, InferenceStats};
    use crate::state::Agent;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn agent(id: &str, parent_id: Option<&str>) -> Agent {
        Agent {
            company_id: None,
            id: id.to_string(),
            name: id.to_string(),
            role: "Test".to_string(),
            parent_id: parent_id.map(str::to_string),
            system_prompt: "Test".to_string(),
            tools: Vec::new(),
            model: None,
            provider: None,
            temperature: None,
            telemetry: None,
            scheduled_tasks: None,
            pending_messages: None,
            issue_triggers: None,
        }
    }

    async fn orchestrator() -> Orchestrator {
        let mut state = CompanyState::init("mem://", None, None).await.unwrap();
        state.add_agent(agent("root", None)).await.unwrap();
        state.add_agent(agent("child", Some("root"))).await.unwrap();
        state.settings = Some(json!({ "provider": "gemini", "apiKey": "secret", "executionEnabled": false }));
        let path = std::env::temp_dir().join(format!("actualised-orchestrator-test-{}", uuid::Uuid::new_v4()));
        let memory = MemoryManager::new(path).unwrap();
        memory.setup_agent_dir("root").unwrap();
        memory.setup_agent_dir("child").unwrap();
        Orchestrator::new(state, memory)
    }

    fn call(name: &str, args: serde_json::Value) -> ToolCall {
        ToolCall { id: format!("call-{name}"), name: name.to_string(), args }
    }

    struct CountingInferenceEngine(Arc<AtomicUsize>);

    #[async_trait]
    impl InferenceEngine for CountingInferenceEngine {
        async fn generate_response(&self, _system_prompt: &str, _user_prompt: &str, _tools: Vec<crate::inference::Tool>) -> Result<InferenceResponse, String> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(InferenceResponse {
                result: InferenceResult::Text("configured response".to_string()),
                stats: InferenceStats { prompt_tokens: 1, completion_tokens: 1, total_tokens: 2 },
            })
        }
    }

    #[test]
    fn root_admin_tool_library_contains_expected_capabilities() {
        let names = root_admin_tools().into_iter().map(|tool| tool.name).collect::<Vec<_>>();
        assert!(names.contains(&"inspect_company".to_string()));
        assert!(names.contains(&"start_company".to_string()));
        assert!(names.contains(&"stop_company".to_string()));
        assert!(names.contains(&"read_agent_memory".to_string()));
        assert!(names.contains(&"create_agent".to_string()));
        assert!(names.contains(&"create_tool".to_string()));
    }

    #[tokio::test]
    async fn root_admin_tools_inspect_without_secrets_and_restrict_children() {
        let mut orchestrator = orchestrator().await;
        let inspection = orchestrator.execute_root_admin_tool("root", &call("inspect_company", json!({}))).await.unwrap().unwrap();
        assert!(inspection.contains("gemini"));
        assert!(!inspection.contains("secret"));

        let denied = orchestrator.execute_root_admin_tool("child", &call("stop_company", json!({}))).await.unwrap().unwrap_err();
        assert!(denied.contains("restricted"));
    }

    #[tokio::test]
    async fn root_admin_tools_manage_lifecycle_and_memory() {
        let mut orchestrator = orchestrator().await;
        orchestrator.memory.write_memory("child", "notes.md", "child notes").unwrap();

        let memory = orchestrator.execute_root_admin_tool("root", &call("read_agent_memory", json!({ "agent_id": "child", "file_name": "notes.md" }))).await.unwrap().unwrap();
        assert_eq!(memory, "child notes");

        orchestrator.execute_root_admin_tool("root", &call("write_shared_file", json!({ "path": "plans/roadmap.md", "content": "roadmap" }))).await.unwrap().unwrap();
        let shared = orchestrator.execute_root_admin_tool("root", &call("read_shared_file", json!({ "path": "plans/roadmap.md" }))).await.unwrap().unwrap();
        assert_eq!(shared, "roadmap");

        orchestrator.execute_root_admin_tool("root", &call("start_company", json!({}))).await.unwrap().unwrap();
        assert_eq!(orchestrator.state.settings.as_ref().unwrap()["executionEnabled"], true);
        orchestrator.execute_root_admin_tool("root", &call("stop_company", json!({}))).await.unwrap().unwrap();
        assert_eq!(orchestrator.state.settings.as_ref().unwrap()["executionEnabled"], false);
    }

    #[tokio::test]
    async fn root_admin_tools_create_agents_and_tools() {
        let mut orchestrator = orchestrator().await;
        orchestrator.execute_root_admin_tool("root", &call("create_tool", json!({
            "name": "search_docs",
            "description": "Search documentation",
            "parameters": { "type": "object" },
            "assign_to_root": true
        }))).await.unwrap().unwrap();
        assert!(orchestrator.state.tools.iter().any(|tool| tool.name == "search_docs"));
        assert!(orchestrator.state.agents.iter().find(|agent| agent.id == "root").unwrap().tools.contains(&"search_docs".to_string()));

        orchestrator.execute_root_admin_tool("root", &call("create_agent", json!({
            "id": "researcher",
            "name": "Researcher",
            "role": "Research",
            "system_prompt": "Research carefully",
            "parent_id": "root",
            "tools": ["search_docs"]
        }))).await.unwrap().unwrap();
        assert!(orchestrator.state.agents.iter().any(|agent| agent.id.ends_with("researcher")));
    }

    #[tokio::test]
    async fn configured_inference_engine_is_reused_across_cycles() {
        let mut orchestrator = orchestrator().await;
        let calls = Arc::new(AtomicUsize::new(0));
        orchestrator.set_inference(Box::new(CountingInferenceEngine(Arc::clone(&calls))));

        orchestrator.queue_message("root", "test message 1".to_string()).await.unwrap();
        orchestrator.run().await.unwrap();
        
        orchestrator.queue_message("root", "test message 2".to_string()).await.unwrap();
        orchestrator.run().await.unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert!(orchestrator.agent_contexts.get("root").unwrap().history.iter().any(|turn| turn.content == "configured response"));
    }

    #[tokio::test]
    async fn repeat_inspect_company_is_rejected_until_action_call() {
        let mut orchestrator = orchestrator().await;

        // 1. First inspection succeeds
        let first = orchestrator.execute_root_admin_tool("root", &call("inspect_company", json!({}))).await.unwrap();
        assert!(first.is_ok());

        // 2. Repeat inspection without intervening action is rejected
        let repeated = orchestrator.execute_root_admin_tool("root", &call("inspect_company", json!({}))).await.unwrap();
        assert!(repeated.is_err());
        assert_eq!(
            repeated.unwrap_err(),
            "Repeat inspection of 'inspect_company' is disallowed without an intervening action. You have already inspected the company state; proceed with taking an action or assigning a task."
        );

        // 3. Intervening action call (e.g., send_message)
        let action = orchestrator.execute_root_admin_tool("root", &call("send_message", json!({
            "agent_id": "child",
            "message": "Continue with task"
        }))).await.unwrap();
        assert!(action.is_ok());

        // 4. Inspection now succeeds again
        let after_action = orchestrator.execute_root_admin_tool("root", &call("inspect_company", json!({}))).await.unwrap();
        assert!(after_action.is_ok());
    }

    #[tokio::test]
    async fn repeat_read_agent_memory_is_rejected_until_action_call() {
        let mut orchestrator = orchestrator().await;
        orchestrator.memory.write_memory("child", "notes.md", "notes content").unwrap();
        orchestrator.memory.write_memory("child", "todo.md", "todo content").unwrap();

        // 1. First read of notes.md succeeds
        let read1 = orchestrator.execute_root_admin_tool("root", &call("read_agent_memory", json!({
            "agent_id": "child",
            "file_name": "notes.md"
        }))).await.unwrap();
        assert_eq!(read1.unwrap(), "notes content");

        // 2. Reading a different memory file (todo.md) succeeds
        let read_other = orchestrator.execute_root_admin_tool("root", &call("read_agent_memory", json!({
            "agent_id": "child",
            "file_name": "todo.md"
        }))).await.unwrap();
        assert_eq!(read_other.unwrap(), "todo content");

        // 3. Repeat read of exact same memory file (child, notes.md) without intervening action is rejected
        let repeat_read = orchestrator.execute_root_admin_tool("root", &call("read_agent_memory", json!({
            "agent_id": "child",
            "file_name": "notes.md"
        }))).await.unwrap();
        assert!(repeat_read.is_err());
        assert_eq!(
            repeat_read.unwrap_err(),
            "Repeat inspection of memory 'child/notes.md' is disallowed without an intervening action. You have already read this memory file; proceed with taking an action or assigning a task."
        );

        // 4. Intervening action (e.g. write_shared_file)
        let action = orchestrator.execute_root_admin_tool("root", &call("write_shared_file", json!({
            "path": "specs/shared.md",
            "content": "new shared content"
        }))).await.unwrap();
        assert!(action.is_ok());

        // 5. Reading notes.md succeeds again
        let read_after_action = orchestrator.execute_root_admin_tool("root", &call("read_agent_memory", json!({
            "agent_id": "child",
            "file_name": "notes.md"
        }))).await.unwrap();
        assert_eq!(read_after_action.unwrap(), "notes content");
    }

    #[tokio::test]
    async fn repeat_read_shared_file_is_rejected_until_action_call() {
        let mut orchestrator = orchestrator().await;
        orchestrator.memory.write_shared("plans/roadmap.md", "initial roadmap").unwrap();
        orchestrator.memory.write_shared("plans/architecture.md", "architecture doc").unwrap();

        // 1. First read succeeds
        let read1 = orchestrator.execute_root_admin_tool("root", &call("read_shared_file", json!({
            "path": "plans/roadmap.md"
        }))).await.unwrap();
        assert_eq!(read1.unwrap(), "initial roadmap");

        // 2. Reading another shared file succeeds
        let read2 = orchestrator.execute_root_admin_tool("root", &call("read_shared_file", json!({
            "path": "plans/architecture.md"
        }))).await.unwrap();
        assert_eq!(read2.unwrap(), "architecture doc");

        // 3. Re-reading exact same path is rejected
        let repeat = orchestrator.execute_root_admin_tool("root", &call("read_shared_file", json!({
            "path": "plans/roadmap.md"
        }))).await.unwrap();
        assert!(repeat.is_err());
        assert_eq!(
            repeat.unwrap_err(),
            "Repeat inspection of shared file 'plans/roadmap.md' is disallowed without an intervening action. You have already read this file; proceed with taking an action or assigning a task."
        );

        // 4. Action resets inspection tracker (e.g., start_company)
        let action = orchestrator.execute_root_admin_tool("root", &call("start_company", json!({}))).await.unwrap();
        assert!(action.is_ok());

        // 5. Re-reading succeeds after action
        let read_after = orchestrator.execute_root_admin_tool("root", &call("read_shared_file", json!({
            "path": "plans/roadmap.md"
        }))).await.unwrap();
        assert_eq!(read_after.unwrap(), "initial roadmap");
    }

    struct MockCustomExecutor;

    #[async_trait]
    impl ToolExecutor for MockCustomExecutor {
        async fn execute(&self, _agent_id: &str, tool_call: &ToolCall) -> Result<String, String> {
            Ok(format!("Executed {}", tool_call.name))
        }
    }

    #[tokio::test]
    async fn tool_executor_action_tool_resets_inspection_tracker() {
        let mut orchestrator = orchestrator().await;
        orchestrator.set_tool_executor(Arc::new(MockCustomExecutor));

        // Root inspects company
        let first = orchestrator.execute_root_admin_tool("root", &call("inspect_company", json!({}))).await.unwrap();
        assert!(first.is_ok());
        assert!(orchestrator.inspection_trackers.get("root").unwrap().inspected_tools.contains("inspect_company"));

        // Reset inspection tracker for root
        orchestrator.reset_inspection_tracker("root");
        assert!(!orchestrator.inspection_trackers.get("root").unwrap().inspected_tools.contains("inspect_company"));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn orchestrator_workspace_read_write_and_fallback_tests() {
        let temp_dir = std::env::temp_dir().join(format!("actualised_orch_ws_{}", uuid::Uuid::new_v4().simple()));
        let ws = Arc::new(crate::vcs::LocalGitWorkspaceProvider::new_in_repo(&temp_dir).unwrap());

        let mut orchestrator = orchestrator().await;
        orchestrator.set_workspace(Arc::clone(&ws) as Arc<dyn WorkspaceProvider>);

        // 1. Director writes shared file via execute_root_admin_tool -> syncs to both memory and workspace disk
        let write_res = orchestrator.execute_root_admin_tool("root", &call("write_shared_file", json!({
            "path": "res://specs/gdd.json",
            "content": "{\"genre\": \"ARPG\"}"
        }))).await.unwrap();
        assert!(write_res.is_ok());

        // Verify written to memory
        assert_eq!(orchestrator.memory.read_shared("res://specs/gdd.json").unwrap(), "{\"genre\": \"ARPG\"}");
        // Verify written to disk in git working tree (canonically stripped)
        let disk_content = ws.read_file("root", "specs/gdd.json").await.unwrap();
        assert_eq!(disk_content, "{\"genre\": \"ARPG\"}");

        // 2. Direct write to workspace disk (not in memory) -> read_shared_file seamlessly falls back to workspace
        ws.write_file("john", "specs/interface_contracts.json", "contracts content", None).await.unwrap();
        let fallback_read = orchestrator.execute_root_admin_tool("root", &call("read_shared_file", json!({
            "path": "specs/interface_contracts.json"
        }))).await.unwrap();
        assert_eq!(fallback_read.unwrap(), "contracts content");

        // 3. Child agent calls read_shared_file
        let child_read = orchestrator.execute_root_admin_tool("child", &call("read_shared_file", json!({
            "path": "res://specs/gdd.json"
        }))).await.unwrap();
        assert_eq!(child_read.unwrap(), "{\"genre\": \"ARPG\"}");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn non_root_agent_can_message_any_peer_across_tree() {
        let mut orchestrator = orchestrator().await;
        orchestrator.state.add_agent(agent("eng_lead", Some("root"))).await.unwrap();
        orchestrator.state.add_agent(agent("frontend", Some("eng_lead"))).await.unwrap();
        orchestrator.state.add_agent(agent("designer", Some("root"))).await.unwrap();

        // Leaf IC ("frontend") sends directly to peer in another branch ("designer")
        let res = orchestrator
            .execute_root_admin_tool(
                "frontend",
                &call(
                    "send_message",
                    json!({
                        "agent_id": "designer",
                        "message": "Can you share the updated button specs?",
                        "thread_id": "ui-buttons"
                    }),
                ),
            )
            .await
            .unwrap();
        assert!(res.is_ok(), "Non-root agent must be able to message any colleague");

        // Verify persisted in both message bus and SurrealDB state as queued
        let queued = orchestrator
            .get_messages(MessageFilter {
                from_agent_id: Some("frontend".to_string()),
                to_agent_id: Some("designer".to_string()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].status, "queued");
        assert_eq!(queued[0].thread_id.as_deref(), Some("ui-buttons"));

        // Coordinator dispatches queued message into designer's inbox
        let dispatched_count = orchestrator.dispatch_queued_messages().await.unwrap();
        assert_eq!(dispatched_count, 1);

        let designer = orchestrator.state.agents.iter().find(|a| a.id == "designer").unwrap();
        let pending = designer.pending_messages.as_ref().unwrap();
        assert_eq!(pending.len(), 1);
        assert!(pending[0].contains("Can you share the updated button specs?"));
        assert!(pending[0].contains("[thread: ui-buttons]"));
    }

    struct PromptCapturingEngine {
        captured_prompts: Arc<std::sync::Mutex<Vec<(String, Vec<String>)>>>,
    }

    #[async_trait]
    impl InferenceEngine for PromptCapturingEngine {
        async fn generate_response(
            &self,
            system_prompt: &str,
            _user_prompt: &str,
            tools: Vec<crate::inference::Tool>,
        ) -> Result<InferenceResponse, String> {
            self.captured_prompts.lock().unwrap().push((
                system_prompt.to_string(),
                tools.into_iter().map(|t| t.name).collect(),
            ));
            Ok(InferenceResponse {
                result: InferenceResult::Text("acknowledged".to_string()),
                stats: InferenceStats {
                    prompt_tokens: 1_000,
                    completion_tokens: 500,
                    total_tokens: 1_500,
                },
            })
        }
    }

    #[tokio::test]
    async fn org_chart_context_send_message_tool_and_cost_tracking_work_end_to_end() {
        let mut orchestrator = orchestrator().await;
        let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
        orchestrator.set_inference(Box::new(PromptCapturingEngine {
            captured_prompts: Arc::clone(&captured),
        }));

        // Queue operator message to non-root child
        orchestrator.queue_message("child", "Kick off sprint".to_string()).await.unwrap();
        orchestrator.run().await.unwrap();

        // 1. Verify org chart and send_message tool were provided to the non-root child
        let prompts = captured.lock().unwrap();
        assert_eq!(prompts.len(), 1);
        assert!(prompts[0].0.contains("Company Organization & Agent Directory"));
        assert!(prompts[0].0.contains("root"));
        assert!(prompts[0].0.contains("[YOU]"));
        assert!(prompts[0].1.contains(&"send_message".to_string()));

        // 2. Verify message lifecycle timestamps & attached cost record
        let messages = orchestrator.get_messages(MessageFilter::default()).await.unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].status, "completed");
        assert!(messages[0].dispatched_at.is_some());
        assert!(messages[0].started_at.is_some());
        assert!(messages[0].completed_at.is_some());
        let usage = messages[0].usage.as_ref().expect("usage should be attached");
        assert_eq!(usage.total_tokens, 1_500);
        assert!(usage.estimated_cost_usd > 0.0);

        // 3. Verify company cost summary reflects completed message and agent spend
        let summary = orchestrator.get_cost_summary().await.unwrap();
        assert_eq!(summary.total_messages, 1);
        assert_eq!(summary.completed_messages, 1);
        assert_eq!(summary.total_tokens, 1_500);
        assert!(summary.total_estimated_cost_usd > 0.0);
    }

    /// Demonstrates plugging in an external channel adapter (e.g., Slack) behind `MessageBus`.
    struct MockSlackChannelBus {
        channel_name: String,
        inner: InMemoryMessageBus,
    }

    #[async_trait]
    impl MessageBus for MockSlackChannelBus {
        async fn enqueue(&self, mut message: AgentMessage) -> Result<AgentMessage, String> {
            message.channel = self.channel_name.clone();
            message.metadata = Some(json!({ "slack_channel": self.channel_name }));
            self.inner.enqueue(message).await
        }
        async fn poll_queued(&self, channel: Option<&str>) -> Result<Vec<AgentMessage>, String> {
            self.inner.poll_queued(channel.or(Some(self.channel_name.as_str()))).await
        }
        async fn update_status(&self, message_id: &str, status: MessageStatus, timestamp: i64) -> Result<(), String> {
            self.inner.update_status(message_id, status, timestamp).await
        }
        async fn attach_usage(&self, message_id: &str, usage: TurnCostRecord) -> Result<(), String> {
            self.inner.attach_usage(message_id, usage).await
        }
        async fn list_messages(&self, filter: &MessageFilter) -> Result<Vec<AgentMessage>, String> {
            self.inner.list_messages(filter).await
        }
    }

    #[tokio::test]
    async fn custom_message_bus_adapter_integrates_with_coordinator() {
        let mut orchestrator = orchestrator().await;
        let slack_bus = Arc::new(MockSlackChannelBus {
            channel_name: "#agent-ops".to_string(),
            inner: InMemoryMessageBus::new(),
        });
        orchestrator.set_message_bus(slack_bus);

        let enqueued = orchestrator
            .send_agent_message("child", "root", "Build passed!".to_string(), None, None)
            .await
            .unwrap();
        assert_eq!(enqueued.channel, "#agent-ops");
        assert_eq!(enqueued.metadata.unwrap()["slack_channel"], "#agent-ops");

        let count = orchestrator.dispatch_queued_messages().await.unwrap();
        assert_eq!(count, 1);

        let msgs = orchestrator
            .get_messages(MessageFilter {
                channel: Some("#agent-ops".to_string()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].status, "dispatched");
    }
}
