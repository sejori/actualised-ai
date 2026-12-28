export interface AgentTelemetry {
  prompt_tokens: number;
  completion_tokens: number;
  total_tokens: number;
  turns_taken: number;
  projects_completed: number;
  estimated_cost_usd?: number;
  last_active_at?: number | null;
}

export interface Agent {
  company_id?: string | null;
  id: string;
  name: string;
  role: string;
  parent_id?: string | null;
  system_prompt: string;
  tools: string[];
  model?: string | null;
  provider?: string | null;
  temperature?: number | null;
  telemetry?: AgentTelemetry | null;
  scheduled_tasks?: unknown[] | null;
  pending_messages?: string[] | null;
  issue_triggers?: string[] | null;
}

export interface Project {
  company_id?: string | null;
  id: string;
  title: string;
  description: string;
}

export interface ToolDefinition {
  company_id?: string | null;
  name: string;
  description: string;
  parameters: Record<string, unknown>;
}

export interface CompanySnapshot {
  company_id: string | null;
  company_name: string | null;
  agents: Agent[];
  projects: Project[];
  tools: ToolDefinition[];
  issues: unknown[];
  batch_jobs: unknown[];
  repository: Record<string, unknown> | null;
  settings: Record<string, unknown> | null;
  shared_files?: Record<string, string>;
}

export interface Env {
  COMPANY_TEAM: DurableObjectNamespace;
  COMPANY_REGISTRY: DurableObjectNamespace;
  CYCLE_INTERVAL_MS?: string;
  /** Optional bearer token for self-hosted or multi-tenant platform auth */
  API_AUTH_TOKEN?: string;
}
