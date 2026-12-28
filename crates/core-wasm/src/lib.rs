use wasm_bindgen::prelude::*;
use actualised_core::state::{CompanyState, Agent, Project};
use actualised_core::default_company::seed_default_company;
use actualised_core::memory::MemoryManager;
use actualised_core::orchestrator::Orchestrator;
use actualised_core::inference::{InferenceConfig, build_engine, Tool};
use actualised_core::queue::RateLimitConfig;
// wasm imports

// When the `wee_alloc` feature is enabled, use `wee_alloc` as the global allocator.
// #[cfg(feature = "wee_alloc")]
// alloc
// #[global_allocator]
// static ALLOC: wee_alloc::WeeAlloc = wee_alloc::WeeAlloc::INIT;

#[wasm_bindgen]
pub struct OrchestratorWasm {
    inner: Orchestrator,
}

#[wasm_bindgen]
impl OrchestratorWasm {
    #[wasm_bindgen]
    pub async fn init() -> Result<OrchestratorWasm, JsValue> {
        console_error_panic_hook::set_once();

        let state = CompanyState::init("mem://", None, None).await
            .map_err(|e| JsValue::from_str(&format!("State Init Error: {}", e)))?;
        let memory = MemoryManager::new("/mock/memory/path")
            .map_err(|e| JsValue::from_str(&format!("Memory Init Error: {}", e)))?;

        Ok(OrchestratorWasm {
            inner: Orchestrator::new(state, memory)
        })
    }

    #[wasm_bindgen]
    pub fn from_snapshot(snapshot_json: &str) -> Result<OrchestratorWasm, JsValue> {
        console_error_panic_hook::set_once();
        let state = CompanyState::from_json(snapshot_json)
            .map_err(|e| JsValue::from_str(&format!("Snapshot Parse Error: {}", e)))?;
        let memory = MemoryManager::new("/mock/memory/path")
            .map_err(|e| JsValue::from_str(&format!("Memory Init Error: {}", e)))?;
        Ok(OrchestratorWasm {
            inner: Orchestrator::new(state, memory)
        })
    }

    #[wasm_bindgen]
    pub fn export_snapshot(&self) -> Result<String, JsValue> {
        self.inner.state.to_json()
            .map_err(|e| JsValue::from_str(&format!("Snapshot Export Error: {}", e)))
    }

    #[wasm_bindgen]
    pub fn import_snapshot(&mut self, snapshot_json: &str) -> Result<(), JsValue> {
        let state = CompanyState::from_json(snapshot_json)
            .map_err(|e| JsValue::from_str(&format!("Snapshot Import Error: {}", e)))?;
        self.inner.state = state;
        Ok(())
    }

    #[wasm_bindgen]
    pub async fn add_agent(&mut self, agent_json: JsValue) -> Result<(), JsValue> {
        let agent: Agent = serde_wasm_bindgen::from_value(agent_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid Agent JSON: {}", e)))?;
        self.inner.state.add_agent(agent).await
            .map_err(|e| JsValue::from_str(&format!("Failed to add agent: {}", e)))?;
        Ok(())
    }

    #[wasm_bindgen]
    pub async fn update_agent(&mut self, id: &str, agent_json: JsValue) -> Result<(), JsValue> {
        let agent: Agent = serde_wasm_bindgen::from_value(agent_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid Agent JSON: {}", e)))?;
        self.inner.state.update_agent(id, agent).await
            .map_err(|e| JsValue::from_str(&format!("Failed to update agent: {}", e)))?;
        Ok(())
    }

    #[wasm_bindgen]
    pub async fn remove_agent(&mut self, id: &str) -> Result<(), JsValue> {
        self.inner.state.remove_agent(id).await
            .map_err(|e| JsValue::from_str(&format!("Failed to remove agent: {}", e)))?;
        Ok(())
    }

    #[wasm_bindgen]
    pub fn get_agents(&self) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(&self.inner.state.agents)
            .map_err(|e| JsValue::from_str(&format!("Serialization error: {}", e)))
    }

    #[wasm_bindgen]
    pub fn get_company_name(&self) -> Option<String> {
        self.inner.state.company_name.clone()
    }

    #[wasm_bindgen]
    pub async fn found_company(&mut self, name: String) -> Result<(), JsValue> {
        let name = name.trim();
        if name.is_empty() {
            return Err(JsValue::from_str("Company name is required"));
        }
        if self.inner.state.company_name.is_some() || !self.inner.state.agents.is_empty() {
            return Err(JsValue::from_str("A company already exists"));
        }
        seed_default_company(&mut self.inner.state).await
            .map_err(|e| JsValue::from_str(&format!("Default company seed error: {}", e)))?;
        self.inner.state.set_company_name(name.to_string()).await
            .map_err(|e| JsValue::from_str(&format!("Company name error: {}", e)))
    }

    // --- Tools ---

    #[wasm_bindgen]
    pub fn get_tools(&self) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(&self.inner.state.tools)
            .map_err(|e| JsValue::from_str(&format!("Serialization error: {}", e)))
    }

    #[wasm_bindgen]
    pub async fn add_tool(&mut self, tool_json: JsValue) -> Result<(), JsValue> {
        let tool: Tool = serde_wasm_bindgen::from_value(tool_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid Tool JSON: {}", e)))?;
        self.inner.state.add_tool(tool).await
            .map_err(|e| JsValue::from_str(&format!("Failed to add tool: {}", e)))?;
        Ok(())
    }

    #[wasm_bindgen]
    pub async fn update_tool(&mut self, name: &str, tool_json: JsValue) -> Result<(), JsValue> {
        let tool: Tool = serde_wasm_bindgen::from_value(tool_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid Tool JSON: {}", e)))?;
        self.inner.state.update_tool(name, tool).await
            .map_err(|e| JsValue::from_str(&format!("Failed to update tool: {}", e)))?;
        Ok(())
    }

    #[wasm_bindgen]
    pub async fn remove_tool(&mut self, name: &str) -> Result<(), JsValue> {
        self.inner.state.remove_tool(name).await
            .map_err(|e| JsValue::from_str(&format!("Failed to remove tool: {}", e)))?;
        Ok(())
    }

    // --- Shared Files ---

    #[wasm_bindgen]
    pub fn get_shared_files(&self) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(&self.inner.state.issues)
            .map_err(|e| JsValue::from_str(&format!("Serialization error: {}", e)))
    }

    
    
    // --- Projects ---
    #[wasm_bindgen]
    pub async fn add_project(&mut self, project_json: JsValue) -> Result<(), JsValue> {
        let project: Project = serde_wasm_bindgen::from_value(project_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid Project JSON: {}", e)))?;
        self.inner.state.add_project(project).await
            .map_err(|e| JsValue::from_str(&format!("Failed to add project: {}", e)))?;
        Ok(())
    }

    #[wasm_bindgen]
    pub fn get_projects(&self) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(&self.inner.state.projects)
            .map_err(|e| JsValue::from_str(&format!("Serialization error: {}", e)))
    }

    // --- Orchestration ---
    #[wasm_bindgen]
    pub async fn run_orchestrator(&mut self) -> Result<(), JsValue> {
        self.inner.run().await.map_err(|e| JsValue::from_str(&e))?;
        Ok(())
    }

    #[wasm_bindgen]
    pub async fn update_company_settings(&mut self, settings_json: JsValue) -> Result<(), JsValue> {
        let settings: serde_json::Value = serde_wasm_bindgen::from_value(settings_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid settings JSON: {}", e)))?;
        self.inner.state.update_company_settings(settings).await
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(())
    }

    #[wasm_bindgen]
    pub fn configure_inference(&mut self, config_json: JsValue) -> Result<(), JsValue> {
        let config: InferenceConfig = serde_wasm_bindgen::from_value(config_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid inference config: {}", e)))?;

        self.inner.set_inference(build_engine(&config));
        Ok(())
    }

    #[wasm_bindgen]
    pub fn configure_rate_limits(&mut self, config_json: JsValue) -> Result<(), JsValue> {
        let config: RateLimitConfig = serde_wasm_bindgen::from_value(config_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid rate limit config: {}", e)))?;

        self.inner.set_rate_limit(config);
        Ok(())
    }

    #[wasm_bindgen]
    pub fn get_agent_memories(&self, agent_id: &str) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(&self.inner.memory.read_memories(agent_id))
            .map_err(|e| JsValue::from_str(&format!("Serialization error: {}", e)))
    }

    #[wasm_bindgen]
    pub fn get_agent_memory_tree(&self, agent_id: &str) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(&self.inner.get_agent_memory_tree(agent_id))
            .map_err(|e| JsValue::from_str(&format!("Serialization error: {}", e)))
    }

    #[wasm_bindgen]
    pub fn get_shared_tree(&self) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(&self.inner.get_shared_tree())
            .map_err(|e| JsValue::from_str(&format!("Serialization error: {}", e)))
    }

    #[wasm_bindgen]
    pub fn get_agent_context(&self, agent_id: &str) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(&self.inner.get_agent_context(agent_id))
            .map_err(|e| JsValue::from_str(&format!("Serialization error: {}", e)))
    }

    #[wasm_bindgen]
    pub async fn send_agent_message(&mut self, agent_id: String, message: String) -> Result<(), JsValue> {
        self.inner.queue_message(&agent_id, message).await.map_err(|e| JsValue::from_str(&e))?;
        Ok(())
    }

    #[wasm_bindgen]
    pub async fn post_agent_message(
        &mut self,
        from_agent_id: String,
        to_agent_id: String,
        message: String,
        channel: Option<String>,
        thread_id: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let enqueued = self
            .inner
            .send_agent_message(&from_agent_id, &to_agent_id, message, channel, thread_id)
            .await
            .map_err(|e| JsValue::from_str(&e))?;
        serde_wasm_bindgen::to_value(&enqueued)
            .map_err(|e| JsValue::from_str(&format!("Serialization error: {}", e)))
    }

    #[wasm_bindgen]
    pub async fn get_messages(&self, filter_json: JsValue) -> Result<JsValue, JsValue> {
        let filter: actualised_core::messaging::MessageFilter = if filter_json.is_null() || filter_json.is_undefined() {
            actualised_core::messaging::MessageFilter::default()
        } else {
            serde_wasm_bindgen::from_value(filter_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid MessageFilter: {}", e)))?
        };
        let messages = self
            .inner
            .get_messages(filter)
            .await
            .map_err(|e| JsValue::from_str(&e))?;
        serde_wasm_bindgen::to_value(&messages)
            .map_err(|e| JsValue::from_str(&format!("Serialization error: {}", e)))
    }

    #[wasm_bindgen]
    pub async fn get_cost_summary(&self) -> Result<JsValue, JsValue> {
        let summary = self
            .inner
            .get_cost_summary()
            .await
            .map_err(|e| JsValue::from_str(&e))?;
        serde_wasm_bindgen::to_value(&summary)
            .map_err(|e| JsValue::from_str(&format!("Serialization error: {}", e)))
    }
}
