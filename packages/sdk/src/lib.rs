#![deny(clippy::all)]
use napi_derive::napi;
use actualised_core::state::{Agent, CompanyState};
use actualised_core::inference::{build_engine, Tool};
use actualised_core::orchestrator::Orchestrator;
use actualised_core::memory::MemoryManager;
use actualised_core::default_company::seed_default_company;
use std::sync::Arc;
use std::collections::HashMap;
use tokio::sync::{Mutex, oneshot};

use async_trait::async_trait;

type ToolResponseMap = Arc<std::sync::Mutex<HashMap<String, oneshot::Sender<Result<String, String>>>>>;

#[napi]
pub struct Company {
    orchestrator: Arc<Mutex<Orchestrator>>,
    tool_executor: Option<Arc<dyn actualised_core::orchestrator::ToolExecutor>>,
    pending_tool_calls: ToolResponseMap,
}

pub struct AsyncJsToolExecutor {
    tsfn: napi::threadsafe_function::ThreadsafeFunction<(String, String, String, String), napi::threadsafe_function::ErrorStrategy::Fatal>,
    pending_calls: ToolResponseMap,
}

#[async_trait]
impl actualised_core::orchestrator::ToolExecutor for AsyncJsToolExecutor {
    async fn execute(&self, agent_id: &str, tool_call: &actualised_core::inference::ToolCall) -> Result<String, String> {
        let args_json = serde_json::to_string(&tool_call.args).unwrap_or_default();
        let call_id = uuid::Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel();

        {
            let mut map = self.pending_calls.lock().unwrap();
            map.insert(call_id.clone(), tx);
        }

        let status = self.tsfn.call(
            (call_id.clone(), agent_id.to_string(), tool_call.name.clone(), args_json),
            napi::threadsafe_function::ThreadsafeFunctionCallMode::NonBlocking,
        );

        if status != napi::Status::Ok {
            let mut map = self.pending_calls.lock().unwrap();
            map.remove(&call_id);
            return Err(format!("Failed to dispatch tool call to JS: {:?}", status));
        }

        match rx.await {
            Ok(res) => res,
            Err(_) => Err("Tool call cancelled or receiver dropped".to_string()),
        }
    }
}

pub struct SyncJsToolExecutor {
    tsfn: napi::threadsafe_function::ThreadsafeFunction<(String, String, String), napi::threadsafe_function::ErrorStrategy::Fatal>,
}

#[async_trait]
impl actualised_core::orchestrator::ToolExecutor for SyncJsToolExecutor {
    async fn execute(&self, agent_id: &str, tool_call: &actualised_core::inference::ToolCall) -> Result<String, String> {
        let args_json = serde_json::to_string(&tool_call.args).unwrap_or_default();
        let res: Result<String, napi::Error> = self.tsfn.call_async((agent_id.to_string(), tool_call.name.clone(), args_json)).await;
        match res {
            Ok(js_str) => Ok(js_str),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[napi]
impl Company {
    #[napi]
    pub async fn init(name: String, mission: String, state_directory: String, db_path: String) -> napi::Result<Self> {
        println!("Initializing Company: {} - Mission: {}", name, mission);
        let mut state = CompanyState::init(&db_path, None, None).await
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        if !state.agents.is_empty() && state.company_name.is_none() {
            state.set_company_name("Pawsome".to_string()).await
                .map_err(napi::Error::from_reason)?;
        }
        let memory = MemoryManager::new(&state_directory)
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        for agent in &state.agents {
            memory.setup_agent_dir(&agent.id)
                .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        }

        Ok(Self {
            orchestrator: Arc::new(Mutex::new(Orchestrator::new(state, memory))),
            tool_executor: None,
            pending_tool_calls: Arc::new(std::sync::Mutex::new(HashMap::new())),
        })
    }

    #[napi]
    pub async fn init_system_client(state_directory: String, db_path: String, company_id: String) -> napi::Result<Self> {
        let state = CompanyState::init(&db_path, None, Some(company_id)).await
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        let memory = MemoryManager::new(&state_directory)
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        for agent in &state.agents {
            memory.setup_agent_dir(&agent.id)
                .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        }

        Ok(Self {
            orchestrator: Arc::new(Mutex::new(Orchestrator::new(state, memory))),
            tool_executor: None,
            pending_tool_calls: Arc::new(std::sync::Mutex::new(HashMap::new())),
        })
    }

    #[napi]
    pub async fn init_with_token(name: String, mission: String, state_directory: String, db_path: String, token: String, target_company: Option<String>) -> napi::Result<Self> {
        println!("Initializing Authenticated Company: {} - Mission: {}", name, mission);
        let mut state = CompanyState::init(&db_path, Some(token), target_company).await
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        if !state.agents.is_empty() && state.company_name.is_none() {
            state.set_company_name("Pawsome".to_string()).await
                .map_err(napi::Error::from_reason)?;
        }
        let memory = MemoryManager::new(&state_directory)
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        for agent in &state.agents {
            memory.setup_agent_dir(&agent.id)
                .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        }

        Ok(Self {
            orchestrator: Arc::new(Mutex::new(Orchestrator::new(state, memory))),
            tool_executor: None,
            pending_tool_calls: Arc::new(std::sync::Mutex::new(HashMap::new())),
        })
    }

    #[napi]
    pub async fn signup(db_path: String, email: String, pass: String) -> napi::Result<String> {
        actualised_core::auth::signup(&db_path, &email, &pass).await
            .map_err(napi::Error::from_reason)
    }

    #[napi]
    pub async fn get_companies(db_path: String, token: String) -> napi::Result<String> {
        actualised_core::state::get_companies(&db_path, &token).await.map_err(napi::Error::from_reason)
    }

    #[napi]
    pub async fn get_running_company_ids(db_path: String) -> napi::Result<String> {
        actualised_core::state::get_running_company_ids(&db_path).await.map_err(napi::Error::from_reason)
    }

    #[napi]
    pub async fn signin(db_path: String, email: String, pass: String) -> napi::Result<String> {
        actualised_core::auth::signin(&db_path, &email, &pass).await
            .map_err(napi::Error::from_reason)
    }

    #[napi]
    pub async fn update_company_settings(&self, settings_json: String) -> napi::Result<()> {
        let settings: serde_json::Value = serde_json::from_str(&settings_json)
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        self.orchestrator.lock().await.state.update_company_settings(settings).await
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        Ok(())
    }

    #[napi]
    pub async fn get_company_settings(&self) -> Option<String> {
        self.orchestrator.lock().await.state.settings.as_ref()
            .map(|s| s.to_string())
    }

    #[napi]
    pub async fn get_company_name(&self) -> Option<String> {
        self.orchestrator.lock().await.state.company_name.clone()
    }

    #[napi]
    pub async fn get_company_id(&self) -> Option<String> {
        self.orchestrator.lock().await.state.company_id.clone()
    }

    #[napi]
    pub async fn delete_company(&self, id: String) -> napi::Result<()> {
        self.orchestrator.lock().await.state.delete_company(&id).await.map_err(napi::Error::from_reason)
    }

    #[napi]
    pub async fn found_company(&self, name: String) -> napi::Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(napi::Error::from_reason("Company name is required"));
        }
        let mut orchestrator = self.orchestrator.lock().await;
        if orchestrator.state.company_name.is_some() || !orchestrator.state.agents.is_empty() {
            return Err(napi::Error::from_reason("A company already exists"));
        }
        seed_default_company(&mut orchestrator.state).await
            .map_err(napi::Error::from_reason)?;
        orchestrator.state.set_company_name(name.to_string()).await
            .map_err(napi::Error::from_reason)
    }

    #[napi(ts_args_type = "dispatcher: (callId: string, agentId: string, toolName: string, argsJson: string) => void")]
    pub fn register_tool_dispatcher(&mut self, dispatcher: napi::JsFunction) -> napi::Result<()> {
        use napi::threadsafe_function::{ThreadsafeFunction, ErrorStrategy};
        let tsfn: ThreadsafeFunction<(String, String, String, String), ErrorStrategy::Fatal> = dispatcher.create_threadsafe_function(0, |ctx| {
            let (call_id, agent_id, tool_name, args_json): (String, String, String, String) = ctx.value;
            let mut vec = Vec::new();
            vec.push(ctx.env.create_string(&call_id)?);
            vec.push(ctx.env.create_string(&agent_id)?);
            vec.push(ctx.env.create_string(&tool_name)?);
            vec.push(ctx.env.create_string(&args_json)?);
            Ok(vec)
        })?;

        self.tool_executor = Some(Arc::new(AsyncJsToolExecutor {
            tsfn,
            pending_calls: Arc::clone(&self.pending_tool_calls),
        }));
        Ok(())
    }

    #[napi]
    pub fn complete_tool_call(&self, call_id: String, result: String, error: Option<String>) -> napi::Result<()> {
        let mut map = self.pending_tool_calls.lock().unwrap();
        if let Some(tx) = map.remove(&call_id) {
            let res = match error {
                Some(err) if !err.trim().is_empty() => Err(err),
                _ => Ok(result),
            };
            let _ = tx.send(res);
        }
        Ok(())
    }

    #[napi(ts_args_type = "executor: (agentId: string, toolName: string, argsJson: string) => string")]
    pub fn register_tool_executor(&mut self, executor: napi::JsFunction) -> napi::Result<()> {
        use napi::threadsafe_function::{ThreadsafeFunction, ErrorStrategy};
        let tsfn: ThreadsafeFunction<(String, String, String), ErrorStrategy::Fatal> = executor.create_threadsafe_function(0, |ctx| {
            let (agent_id, tool_name, args_json): (String, String, String) = ctx.value;
            let mut vec = Vec::new();
            vec.push(ctx.env.create_string(&agent_id)?);
            vec.push(ctx.env.create_string(&tool_name)?);
            vec.push(ctx.env.create_string(&args_json)?);
            Ok(vec)
        })?;

        self.tool_executor = Some(Arc::new(SyncJsToolExecutor { tsfn }));
        Ok(())
    }

    #[napi]
    pub async fn set_pacing(&self, requests_per_minute: f64, working_hours_start: Option<String>, working_hours_end: Option<String>) -> napi::Result<()> {
        let mut orchestrator = self.orchestrator.lock().await;
        let mut rl = orchestrator.rate_limit.clone();
        rl.requests_per_minute = requests_per_minute;
        if let (Some(s), Some(e)) = (working_hours_start, working_hours_end) {
            rl.working_hours = Some((s, e));
        } else {
            rl.working_hours = None;
        }
        orchestrator.set_rate_limit(rl);
        Ok(())
    }

    #[napi]
    pub async fn configure_inference(&self, config_json: String) -> napi::Result<()> {
        let config_val: serde_json::Value = serde_json::from_str(&config_json)
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        let config = serde_json::from_value(config_val.clone())
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        let mut orch = self.orchestrator.lock().await;
        orch.set_inference(build_engine(&config));
        let _ = orch.state.update_company_settings(config_val).await;
        Ok(())
    }

    #[napi]
    pub async fn add_agent(&self, agent_json: String) -> napi::Result<()> {
        let agent: Agent = serde_json::from_str(&agent_json)
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        self.orchestrator.lock().await.state.add_agent(agent).await
            .map_err(|e| napi::Error::from_reason(e))?;
        Ok(())
    }

    #[napi]
    pub async fn update_agent(&self, id: String, agent_json: String) -> napi::Result<()> {
        let agent: Agent = serde_json::from_str(&agent_json)
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        self.orchestrator.lock().await.state.update_agent(&id, agent).await
            .map_err(|e| napi::Error::from_reason(e))?;
        Ok(())
    }

    #[napi]
    pub async fn remove_agent(&self, id: String) -> napi::Result<()> {
        self.orchestrator.lock().await.state.remove_agent(&id).await
            .map_err(|e| napi::Error::from_reason(e))?;
        Ok(())
    }

    #[napi]
    pub async fn get_agents(&self) -> napi::Result<String> {
        serde_json::to_string(&self.orchestrator.lock().await.state.agents)
            .map_err(|e| napi::Error::from_reason(e.to_string()))
    }

    #[napi]
    pub async fn get_projects(&self) -> napi::Result<String> {
        serde_json::to_string(&self.orchestrator.lock().await.state.projects)
            .map_err(|e| napi::Error::from_reason(e.to_string()))
    }

    #[napi]
    pub async fn get_batch_jobs(&self) -> napi::Result<String> {
        serde_json::to_string(&self.orchestrator.lock().await.state.batch_jobs)
            .map_err(|e| napi::Error::from_reason(e.to_string()))
    }

    // Tools
    #[napi]
    pub async fn add_tool(&self, tool_json: String) -> napi::Result<()> {
        let tool: Tool = serde_json::from_str(&tool_json)
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        self.orchestrator.lock().await.state.add_tool(tool).await
            .map_err(|e| napi::Error::from_reason(e))?;
        Ok(())
    }

    #[napi]
    pub async fn get_tools(&self) -> napi::Result<String> {
        serde_json::to_string(&self.orchestrator.lock().await.state.tools)
            .map_err(|e| napi::Error::from_reason(e.to_string()))
    }

    #[napi]
    pub async fn remove_tool(&self, name: String) -> napi::Result<()> {
        self.orchestrator.lock().await.state.remove_tool(&name).await
            .map_err(napi::Error::from_reason)
    }

    #[napi]
    pub async fn add_shared_file(&self, file_json: String) -> napi::Result<()> {
        let val: serde_json::Value = serde_json::from_str(&file_json)
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        let path = val.get("path").and_then(|v| v.as_str())
            .ok_or_else(|| napi::Error::from_reason("Missing 'path' field in file_json"))?;
        let content = val.get("content").and_then(|v| v.as_str())
            .ok_or_else(|| napi::Error::from_reason("Missing 'content' field in file_json"))?;
        self.orchestrator.lock().await.memory.write_shared(path, content)
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        Ok(())
    }

    #[napi]
    pub async fn get_shared_tree(&self) -> napi::Result<String> {
        serde_json::to_string(&self.orchestrator.lock().await.get_shared_tree())
            .map_err(|e| napi::Error::from_reason(e.to_string()))
    }

    #[napi]
    pub async fn get_agent_memory_tree(&self, agent_id: String) -> napi::Result<String> {
        serde_json::to_string(&self.orchestrator.lock().await.get_agent_memory_tree(&agent_id))
            .map_err(|e| napi::Error::from_reason(e.to_string()))
    }

    #[napi]
    pub async fn get_agent_context(&self, agent_id: String) -> napi::Result<String> {
        serde_json::to_string(&self.orchestrator.lock().await.get_agent_context(&agent_id))
            .map_err(|e| napi::Error::from_reason(e.to_string()))
    }

    #[napi]
    pub async fn queue_message(&self, agent_id: String, message: String) -> napi::Result<()> {
        self.orchestrator.lock().await.queue_message(&agent_id, message).await
            .map_err(napi::Error::from_reason)
    }

    #[napi]
    pub async fn send_agent_message(
        &self,
        from_agent_id: String,
        to_agent_id: String,
        message: String,
        channel: Option<String>,
        thread_id: Option<String>,
    ) -> napi::Result<String> {
        let enqueued = self.orchestrator.lock().await
            .send_agent_message(&from_agent_id, &to_agent_id, message, channel, thread_id)
            .await
            .map_err(napi::Error::from_reason)?;
        serde_json::to_string(&enqueued)
            .map_err(|e| napi::Error::from_reason(e.to_string()))
    }

    #[napi]
    pub async fn get_messages(&self, filter_json: Option<String>) -> napi::Result<String> {
        let filter: actualised_core::messaging::MessageFilter = match filter_json {
            Some(ref raw) if !raw.trim().is_empty() => serde_json::from_str(raw)
                .map_err(|e| napi::Error::from_reason(e.to_string()))?,
            _ => actualised_core::messaging::MessageFilter::default(),
        };
        let messages = self.orchestrator.lock().await
            .get_messages(filter)
            .await
            .map_err(napi::Error::from_reason)?;
        serde_json::to_string(&messages)
            .map_err(|e| napi::Error::from_reason(e.to_string()))
    }

    #[napi]
    pub async fn get_cost_summary(&self) -> napi::Result<String> {
        let summary = self.orchestrator.lock().await
            .get_cost_summary()
            .await
            .map_err(napi::Error::from_reason)?;
        serde_json::to_string(&summary)
            .map_err(|e| napi::Error::from_reason(e.to_string()))
    }

    #[napi]
    pub async fn start(&self) -> napi::Result<()> {
        let mut orchestrator = self.orchestrator.lock().await;
        if let Some(ref executor) = self.tool_executor {
            orchestrator.set_tool_executor(executor.clone());
        }
        orchestrator.run().await.map_err(|e| napi::Error::from_reason(e))?;
        Ok(())
    }

    #[napi]
    pub async fn sync_issue(&self, issue_json: String) -> napi::Result<()> {
        let issue: actualised_core::state::Issue = serde_json::from_str(&issue_json)
            .map_err(|e| napi::Error::from_reason(e.to_string()))?;
        let mut orchestrator = self.orchestrator.lock().await;

        // Add to db cache
        orchestrator.state.upsert_issue(issue.clone()).await
            .map_err(napi::Error::from_reason)?;

        // Assign to the agent's issue_triggers
        if let Some(assignee) = issue.assignee {
            if let Some(mut agent) = orchestrator.state.agents.iter().find(|a| a.id == assignee).cloned() {
                let triggers = agent.issue_triggers.get_or_insert_with(Vec::new);
                if !triggers.contains(&issue.id) && issue.state != "closed" {
                    triggers.push(issue.id.clone());
                    let _ = orchestrator.state.update_agent(&agent.id.clone(), agent).await;
                } else if issue.state == "closed" {
                    triggers.retain(|id| id != &issue.id);
                    let _ = orchestrator.state.update_agent(&agent.id.clone(), agent).await;
                }
            }
        }

        Ok(())
    }
}
