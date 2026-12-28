use crate::state::Agent;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use tokio::sync::RwLock;

/// Lifecycle state of an agent-to-agent or operator-to-agent message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageStatus {
    /// Placed onto the message bus, awaiting coordinator pickup.
    Queued,
    /// Picked up by the coordinator and routed into a worker agent's inbox.
    Dispatched,
    /// Included in a worker agent's active inference turn (task started).
    Delivered,
    /// Worker agent finished processing the turn containing this message.
    Completed,
    /// Delivery or processing failed (e.g., unknown recipient or inference error).
    Failed,
}

impl MessageStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            MessageStatus::Queued => "queued",
            MessageStatus::Dispatched => "dispatched",
            MessageStatus::Delivered => "delivered",
            MessageStatus::Completed => "completed",
            MessageStatus::Failed => "failed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "queued" => Some(MessageStatus::Queued),
            "dispatched" => Some(MessageStatus::Dispatched),
            "delivered" => Some(MessageStatus::Delivered),
            "completed" => Some(MessageStatus::Completed),
            "failed" => Some(MessageStatus::Failed),
            _ => None,
        }
    }
}

impl fmt::Display for MessageStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Token usage and estimated USD cost for a single inference turn.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TurnCostRecord {
    pub provider: String,
    pub model: String,
    pub prompt_tokens: usize,
    pub completion_tokens: usize,
    pub total_tokens: usize,
    pub estimated_cost_usd: f64,
    pub duration_ms: u64,
}

/// A persisted, observable message flowing through the company's message bus.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentMessage {
    pub id: String,
    pub company_id: Option<String>,
    pub from_agent_id: String,
    pub to_agent_id: String,
    pub channel: String,
    pub thread_id: Option<String>,
    pub content: String,
    /// Lifecycle status string: "queued" | "dispatched" | "delivered" | "completed" | "failed"
    pub status: String,
    pub created_at: i64,
    pub dispatched_at: Option<i64>,
    pub started_at: Option<i64>,
    pub completed_at: Option<i64>,
    pub metadata: Option<serde_json::Value>,
    pub usage: Option<TurnCostRecord>,
}

impl AgentMessage {
    pub fn new(
        from_agent_id: impl Into<String>,
        to_agent_id: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        Self {
            id: format!("msg_{}", uuid::Uuid::new_v4().simple()),
            company_id: None,
            from_agent_id: normalize_agent_id(&from_agent_id.into()),
            to_agent_id: normalize_agent_id(&to_agent_id.into()),
            channel: "default".to_string(),
            thread_id: None,
            content: content.into(),
            status: MessageStatus::Queued.as_str().to_string(),
            created_at: chrono::Utc::now().timestamp(),
            dispatched_at: None,
            started_at: None,
            completed_at: None,
            metadata: None,
            usage: None,
        }
    }

    pub fn with_company_id(mut self, company_id: Option<String>) -> Self {
        self.company_id = company_id;
        self
    }

    pub fn with_channel(mut self, channel: impl Into<String>) -> Self {
        self.channel = channel.into();
        self
    }

    pub fn with_thread_id(mut self, thread_id: Option<String>) -> Self {
        self.thread_id = thread_id;
        self
    }

    pub fn with_metadata(mut self, metadata: Option<serde_json::Value>) -> Self {
        self.metadata = metadata;
        self
    }

    pub fn apply_status(&mut self, status: MessageStatus, timestamp: i64) {
        self.status = status.as_str().to_string();
        match status {
            MessageStatus::Queued => {}
            MessageStatus::Dispatched => {
                if self.dispatched_at.is_none() {
                    self.dispatched_at = Some(timestamp);
                }
            }
            MessageStatus::Delivered => {
                if self.dispatched_at.is_none() {
                    self.dispatched_at = Some(timestamp);
                }
                if self.started_at.is_none() {
                    self.started_at = Some(timestamp);
                }
            }
            MessageStatus::Completed | MessageStatus::Failed => {
                self.completed_at = Some(timestamp);
            }
        }
    }
}

/// Query filter for inspecting persisted or queued messages.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MessageFilter {
    /// Matches messages where either `from_agent_id` or `to_agent_id` equals this ID.
    pub agent_id: Option<String>,
    pub from_agent_id: Option<String>,
    pub to_agent_id: Option<String>,
    pub channel: Option<String>,
    pub thread_id: Option<String>,
    pub status: Option<String>,
    pub limit: Option<usize>,
}

impl MessageFilter {
    pub fn matches(&self, msg: &AgentMessage) -> bool {
        if let Some(ref agent_id) = self.agent_id {
            let norm = normalize_agent_id(agent_id);
            if msg.from_agent_id != norm && msg.to_agent_id != norm {
                return false;
            }
        }
        if let Some(ref from) = self.from_agent_id {
            if msg.from_agent_id != normalize_agent_id(from) {
                return false;
            }
        }
        if let Some(ref to) = self.to_agent_id {
            if msg.to_agent_id != normalize_agent_id(to) {
                return false;
            }
        }
        if let Some(ref channel) = self.channel {
            if &msg.channel != channel {
                return false;
            }
        }
        if let Some(ref thread_id) = self.thread_id {
            if msg.thread_id.as_deref() != Some(thread_id.as_str()) {
                return false;
            }
        }
        if let Some(ref status) = self.status {
            if &msg.status != status {
                return false;
            }
        }
        true
    }
}

/// Per-agent observability and cost breakdown.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AgentCostBreakdown {
    pub agent_id: String,
    pub agent_name: String,
    pub role: String,
    pub prompt_tokens: usize,
    pub completion_tokens: usize,
    pub total_tokens: usize,
    pub turns_taken: usize,
    pub estimated_cost_usd: f64,
    pub last_active_at: Option<i64>,
}

/// Company-wide cost and message queue observability summary.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CostSummary {
    pub total_prompt_tokens: usize,
    pub total_completion_tokens: usize,
    pub total_tokens: usize,
    pub total_turns: usize,
    pub total_estimated_cost_usd: f64,
    pub total_messages: usize,
    pub queued_messages: usize,
    pub dispatched_messages: usize,
    pub delivered_messages: usize,
    pub completed_messages: usize,
    pub failed_messages: usize,
    pub by_agent: Vec<AgentCostBreakdown>,
}

/// Normalizes an agent ID by stripping an optional SurrealDB `agent:` table prefix.
pub fn normalize_agent_id(id: &str) -> String {
    id.trim().trim_start_matches("agent:").to_string()
}

/// Estimates USD cost for an inference turn based on token counts and model/provider pricing.
///
/// Custom pricing can be supplied via company settings under `modelPricing`:
/// `{ "<model-substring>": { "inputPerMillion": 0.5, "outputPerMillion": 1.5 } }`
pub fn estimate_cost_usd(
    provider: &str,
    model: &str,
    prompt_tokens: usize,
    completion_tokens: usize,
    custom_pricing: Option<&serde_json::Value>,
) -> f64 {
    let model_lower = model.to_lowercase();
    let provider_lower = provider.to_lowercase();

    if let Some(pricing_map) = custom_pricing.and_then(|v| v.as_object()) {
        for (pattern, rates) in pricing_map {
            if model_lower.contains(&pattern.to_lowercase()) {
                let input_per_m = rates
                    .get("inputPerMillion")
                    .or_else(|| rates.get("input_per_million"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let output_per_m = rates
                    .get("outputPerMillion")
                    .or_else(|| rates.get("output_per_million"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                return (prompt_tokens as f64 / 1_000_000.0) * input_per_m
                    + (completion_tokens as f64 / 1_000_000.0) * output_per_m;
            }
        }
    }

    // Default USD per 1M tokens (input, output)
    let (input_per_m, output_per_m) = if model_lower.contains("gemini-2.5-pro") || model_lower.contains("gemini-1.5-pro") {
        (1.25, 10.0)
    } else if model_lower.contains("gemini-2.5-flash") || model_lower.contains("gemini-2.0-flash") || model_lower.contains("gemini") {
        (0.15, 0.60)
    } else if model_lower.contains("claude-3-5-sonnet") || model_lower.contains("claude-sonnet") {
        (3.0, 15.0)
    } else if model_lower.contains("claude-3-5-haiku") || model_lower.contains("claude-haiku") {
        (0.80, 4.0)
    } else if model_lower.contains("claude-opus") {
        (15.0, 75.0)
    } else if model_lower.contains("gpt-4o-mini") || model_lower.contains("o3-mini") || model_lower.contains("o4-mini") {
        (0.15, 0.60)
    } else if model_lower.contains("gpt-4o") || model_lower.contains("gpt-4.1") {
        (2.50, 10.0)
    } else if model_lower.contains("deepseek") || provider_lower == "doubleword" {
        (0.20, 0.80)
    } else {
        match provider_lower.as_str() {
            "gemini" => (0.15, 0.60),
            "anthropic" => (3.0, 15.0),
            "openai" => (2.50, 10.0),
            "doubleword" => (0.20, 0.80),
            _ => (0.0, 0.0),
        }
    };

    (prompt_tokens as f64 / 1_000_000.0) * input_per_m
        + (completion_tokens as f64 / 1_000_000.0) * output_per_m
}

/// Pluggable transport abstraction for agent-to-agent messaging.
///
/// The default implementation (`InMemoryMessageBus`) stores messages in memory (mirrored to
/// SurrealDB by the orchestrator). External adapters (e.g., Slack, Discord, NATS, Redis)
/// can implement this trait so agents publish into a shared channel and a coordinator polls
/// and routes messages from that channel.
#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait MessageBus: Send + Sync {
    async fn enqueue(&self, message: AgentMessage) -> Result<AgentMessage, String>;
    async fn poll_queued(&self, channel: Option<&str>) -> Result<Vec<AgentMessage>, String>;
    async fn update_status(&self, message_id: &str, status: MessageStatus, timestamp: i64) -> Result<(), String>;
    async fn attach_usage(&self, message_id: &str, usage: TurnCostRecord) -> Result<(), String>;
    async fn list_messages(&self, filter: &MessageFilter) -> Result<Vec<AgentMessage>, String>;
}

/// Default in-memory message bus implementation.
#[derive(Debug, Default)]
pub struct InMemoryMessageBus {
    messages: RwLock<Vec<AgentMessage>>,
}

impl InMemoryMessageBus {
    pub fn new() -> Self {
        Self {
            messages: RwLock::new(Vec::new()),
        }
    }

    pub fn from_messages(messages: Vec<AgentMessage>) -> Self {
        Self {
            messages: RwLock::new(messages),
        }
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl MessageBus for InMemoryMessageBus {
    async fn enqueue(&self, message: AgentMessage) -> Result<AgentMessage, String> {
        let mut guard = self.messages.write().await;
        guard.push(message.clone());
        Ok(message)
    }

    async fn poll_queued(&self, channel: Option<&str>) -> Result<Vec<AgentMessage>, String> {
        let guard = self.messages.read().await;
        let queued = guard
            .iter()
            .filter(|m| m.status == MessageStatus::Queued.as_str())
            .filter(|m| channel.map_or(true, |ch| m.channel == ch))
            .cloned()
            .collect();
        Ok(queued)
    }

    async fn update_status(
        &self,
        message_id: &str,
        status: MessageStatus,
        timestamp: i64,
    ) -> Result<(), String> {
        let mut guard = self.messages.write().await;
        if let Some(msg) = guard.iter_mut().find(|m| m.id == message_id) {
            msg.apply_status(status, timestamp);
            Ok(())
        } else {
            Err(format!("Message '{}' not found", message_id))
        }
    }

    async fn attach_usage(&self, message_id: &str, usage: TurnCostRecord) -> Result<(), String> {
        let mut guard = self.messages.write().await;
        if let Some(msg) = guard.iter_mut().find(|m| m.id == message_id) {
            msg.usage = Some(usage);
            Ok(())
        } else {
            Err(format!("Message '{}' not found", message_id))
        }
    }

    async fn list_messages(&self, filter: &MessageFilter) -> Result<Vec<AgentMessage>, String> {
        let guard = self.messages.read().await;
        let mut matches: Vec<AgentMessage> = guard
            .iter()
            .filter(|m| filter.matches(m))
            .cloned()
            .collect();
        if let Some(limit) = filter.limit {
            if matches.len() > limit {
                let start = matches.len() - limit;
                matches = matches.split_off(start);
            }
        }
        Ok(matches)
    }
}

/// A message routed by a `MessageCoordinator` into a specific worker agent's inbox.
#[derive(Debug, Clone)]
pub struct DispatchedDelivery {
    pub message_id: String,
    pub from_agent_id: String,
    pub to_agent_id: String,
    pub thread_id: Option<String>,
    pub formatted_prompt: String,
}

/// Reads queued messages from a `MessageBus` (e.g., in-memory queue or Slack channel)
/// and decides which worker agent(s) should receive them.
#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait MessageCoordinator: Send + Sync {
    async fn dispatch_pending(
        &self,
        bus: &dyn MessageBus,
        agents: &[Agent],
    ) -> Result<Vec<DispatchedDelivery>, String>;
}

/// Deterministic default coordinator that routes queued messages directly to their
/// addressed worker agent(s), without restricting communication to the org tree.
#[derive(Debug, Default)]
pub struct DefaultMessageCoordinator;

impl DefaultMessageCoordinator {
    pub fn new() -> Self {
        Self
    }

    fn format_sender(from_id: &str, agents: &[Agent]) -> String {
        if from_id == "operator" {
            return "Operator (Human)".to_string();
        }
        if from_id == "system" {
            return "System".to_string();
        }
        if let Some(sender) = agents.iter().find(|a| normalize_agent_id(&a.id) == from_id) {
            format!("{} ({}, id: {})", sender.name, sender.role, normalize_agent_id(&sender.id))
        } else {
            from_id.to_string()
        }
    }

    fn format_delivery(msg: &AgentMessage, sender_label: &str) -> String {
        let thread_suffix = msg
            .thread_id
            .as_deref()
            .map(|t| format!(" [thread: {}]", t))
            .unwrap_or_default();
        format!(
            "[msg_id: {}]{} From {}: {}",
            msg.id, thread_suffix, sender_label, msg.content
        )
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl MessageCoordinator for DefaultMessageCoordinator {
    async fn dispatch_pending(
        &self,
        bus: &dyn MessageBus,
        agents: &[Agent],
    ) -> Result<Vec<DispatchedDelivery>, String> {
        let queued = bus.poll_queued(None).await?;
        let mut deliveries = Vec::new();
        let now = chrono::Utc::now().timestamp();

        for msg in queued {
            let sender_label = Self::format_sender(&msg.from_agent_id, agents);
            let target_norm = normalize_agent_id(&msg.to_agent_id);

            if target_norm == "broadcast" || target_norm == "all" {
                let recipients: Vec<&Agent> = agents
                    .iter()
                    .filter(|a| normalize_agent_id(&a.id) != msg.from_agent_id)
                    .collect();
                if recipients.is_empty() {
                    let _ = bus.update_status(&msg.id, MessageStatus::Failed, now).await;
                    continue;
                }
                let formatted = Self::format_delivery(&msg, &sender_label);
                for recipient in recipients {
                    deliveries.push(DispatchedDelivery {
                        message_id: msg.id.clone(),
                        from_agent_id: msg.from_agent_id.clone(),
                        to_agent_id: normalize_agent_id(&recipient.id),
                        thread_id: msg.thread_id.clone(),
                        formatted_prompt: formatted.clone(),
                    });
                }
                let _ = bus.update_status(&msg.id, MessageStatus::Dispatched, now).await;
            } else if let Some(recipient) = agents
                .iter()
                .find(|a| normalize_agent_id(&a.id) == target_norm)
            {
                let formatted = Self::format_delivery(&msg, &sender_label);
                deliveries.push(DispatchedDelivery {
                    message_id: msg.id.clone(),
                    from_agent_id: msg.from_agent_id.clone(),
                    to_agent_id: normalize_agent_id(&recipient.id),
                    thread_id: msg.thread_id.clone(),
                    formatted_prompt: formatted,
                });
                let _ = bus.update_status(&msg.id, MessageStatus::Dispatched, now).await;
            } else {
                let _ = bus.update_status(&msg.id, MessageStatus::Failed, now).await;
            }
        }

        Ok(deliveries)
    }
}

/// Builds a readable company org-chart and directory string injected into every agent's
/// initial system context. The tree establishes ownership and reporting lines without
/// restricting which agents can message each other.
pub fn build_org_chart_context(agents: &[Agent], current_agent_id: &str) -> String {
    if agents.is_empty() {
        return String::new();
    }

    let current_norm = normalize_agent_id(current_agent_id);
    let mut children_map: HashMap<Option<String>, Vec<&Agent>> = HashMap::new();
    let mut id_set = std::collections::HashSet::new();

    for agent in agents {
        id_set.insert(normalize_agent_id(&agent.id));
    }

    for agent in agents {
        let parent = agent
            .parent_id
            .as_deref()
            .map(normalize_agent_id)
            .filter(|p| !p.is_empty() && id_set.contains(p));
        children_map.entry(parent).or_default().push(agent);
    }

    fn render_tree(
        parent: Option<&str>,
        depth: usize,
        current_norm: &str,
        children_map: &HashMap<Option<String>, Vec<&Agent>>,
        visited: &mut std::collections::HashSet<String>,
        out: &mut String,
    ) {
        let key = parent.map(str::to_string);
        if let Some(nodes) = children_map.get(&key) {
            for agent in nodes {
                let id = normalize_agent_id(&agent.id);
                if !visited.insert(id.clone()) {
                    continue;
                }
                let indent = "  ".repeat(depth);
                let marker = if id == current_norm { " [YOU]" } else { "" };
                out.push_str(&format!(
                    "{}- {} — {} (agent_id: `{}`){}\n",
                    indent, agent.name, agent.role, id, marker
                ));
                render_tree(Some(&id), depth + 1, current_norm, children_map, visited, out);
            }
        }
    }

    let mut tree_str = String::new();
    let mut visited = std::collections::HashSet::new();
    render_tree(None, 0, &current_norm, &children_map, &mut visited, &mut tree_str);

    // Include any agents not reachable from a root (e.g., cycles)
    for agent in agents {
        let id = normalize_agent_id(&agent.id);
        if visited.insert(id.clone()) {
            let marker = if id == current_norm { " [YOU]" } else { "" };
            tree_str.push_str(&format!(
                "- {} — {} (agent_id: `{}`){}\n",
                agent.name, agent.role, id, marker
            ));
        }
    }

    let current_agent = agents.iter().find(|a| normalize_agent_id(&a.id) == current_norm);
    let manager_line = current_agent
        .and_then(|a| a.parent_id.as_deref())
        .map(normalize_agent_id)
        .and_then(|pid| {
            agents
                .iter()
                .find(|a| normalize_agent_id(&a.id) == pid)
                .map(|m| format!("{} ({}, agent_id: `{}`)", m.name, m.role, normalize_agent_id(&m.id)))
        })
        .unwrap_or_else(|| "None (Root / Executive)".to_string());

    let reports: Vec<String> = agents
        .iter()
        .filter(|a| a.parent_id.as_deref().map(normalize_agent_id).as_deref() == Some(current_norm.as_str()))
        .map(|r| format!("{} (`{}`)", r.name, normalize_agent_id(&r.id)))
        .collect();
    let reports_line = if reports.is_empty() {
        "None".to_string()
    } else {
        reports.join(", ")
    };

    format!(
        "=== Company Organization & Agent Directory ===\n\
        Your reporting line: Manager = {manager_line} | Direct reports = {reports_line}\n\
        Organization chart:\n\
        {tree_str}\n\
        Collaboration policy: The org chart above defines ownership and reporting context, NOT communication restrictions. \
        You may use `send_message` to collaborate directly with ANY colleague in the company by their `agent_id` (or `\"broadcast\"` to message everyone)."
    )
}
