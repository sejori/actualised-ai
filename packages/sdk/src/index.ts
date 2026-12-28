import { createRequire } from 'node:module';
import type { Company as NativeCompany } from './native.js';

const { Company } = createRequire(__filename)('../index.js') as { Company: typeof NativeCompany };

export { Company };

export interface RateLimitConfig {
  requestsPerMinute: number;
  workingHours?: {
    start: string;
    end: string;
  };
}

export interface Agent {
  id: string;
  name: string;
  role: string;
  parent_id?: string;
  system_prompt: string;
  tools: string[];
  model?: string;
  provider?: string;
  temperature?: number;
}

export interface Project {
  id: string;
  title: string;
  description: string;
}

export interface TurnCostRecord {
  provider: string;
  model: string;
  prompt_tokens: number;
  completion_tokens: number;
  total_tokens: number;
  estimated_cost_usd: number;
  duration_ms: number;
}

export interface AgentMessage {
  id: string;
  company_id?: string | null;
  from_agent_id: string;
  to_agent_id: string;
  channel: string;
  thread_id?: string | null;
  content: string;
  status: 'queued' | 'dispatched' | 'delivered' | 'completed' | 'failed';
  created_at: number;
  dispatched_at?: number | null;
  started_at?: number | null;
  completed_at?: number | null;
  metadata?: Record<string, unknown> | null;
  usage?: TurnCostRecord | null;
}

export interface MessageFilter {
  agent_id?: string;
  from_agent_id?: string;
  to_agent_id?: string;
  channel?: string;
  thread_id?: string;
  status?: string;
  limit?: number;
}

export interface AgentCostBreakdown {
  agent_id: string;
  agent_name: string;
  role: string;
  prompt_tokens: number;
  completion_tokens: number;
  total_tokens: number;
  turns_taken: number;
  estimated_cost_usd: number;
  last_active_at?: number | null;
}

export interface CostSummary {
  total_prompt_tokens: number;
  total_completion_tokens: number;
  total_tokens: number;
  total_turns: number;
  total_estimated_cost_usd: number;
  total_messages: number;
  queued_messages: number;
  dispatched_messages: number;
  delivered_messages: number;
  completed_messages: number;
  failed_messages: number;
  by_agent: AgentCostBreakdown[];
}

/**
 * A wrapper to interact with the underlying Rust napi bindings.
 * This class serves as the shared API surface for both in-browser and server execution.
 * When in browser, it would hit the HTTPS API. On server, it invokes the node addon.
 */
export class ActualisedClient {
  private company: NativeCompany;

  private constructor(company: NativeCompany) {
    this.company = company;
  }

  static async create(dbPath: string): Promise<ActualisedClient> {
    const company = await Company.init('Test Co', 'Testing', 'state', dbPath);
    return new ActualisedClient(company);
  }

  static async createSystemClient(dbPath: string, companyId: string): Promise<ActualisedClient> {
    const company = await Company.initSystemClient('state', dbPath, companyId);
    return new ActualisedClient(company);
  }

  static async createWithToken(dbPath: string, token: string, companyId?: string): Promise<ActualisedClient> {
    const company = await Company.initWithToken('Test Co', 'Testing', 'state', dbPath, token, companyId || undefined);
    return new ActualisedClient(company);
  }

  static async signup(dbPath: string, email: string, pass: string): Promise<string> {
    return Company.signup(dbPath, email, pass);
  }

  static async signin(dbPath: string, email: string, pass: string): Promise<string> {
    return Company.signin(dbPath, email, pass);
  }

  async updateCompanySettings(settings: any): Promise<void> {
    await this.company.updateCompanySettings(JSON.stringify(settings));
  }

  async getCompanySettings(): Promise<any | null> {
    const settingsStr = await this.company.getCompanySettings();
    return settingsStr ? JSON.parse(settingsStr) : null;
  }

  static async getCompanies(dbPath: string, token: string): Promise<unknown[]> {
    return JSON.parse(await Company.getCompanies(dbPath, token));
  }

  static async getRunningCompanyIds(dbPath: string): Promise<string[]> {
    return JSON.parse(await Company.getRunningCompanyIds(dbPath));
  }

  async deleteCompany(id: string): Promise<void> {
    await this.company.deleteCompany(id);
  }

  async syncIssue(issueJson: string): Promise<void> {
    await this.company.syncIssue(issueJson);
  }

  getCompanyName(): Promise<string | null> {
    return this.company.getCompanyName();
  }

  getCompanyId(): Promise<string | null> {
    return this.company.getCompanyId();
  }

  foundCompany(name: string): Promise<void> {
    return this.company.foundCompany(name);
  }

  async setPacing(config: RateLimitConfig) {
    await this.company.setPacing(
      config.requestsPerMinute,
      config.workingHours?.start,
      config.workingHours?.end
    );
  }

  async getAgents(): Promise<Agent[]> {
    const agentsJson = await this.company.getAgents();
    return JSON.parse(agentsJson);
  }

  async getProjects(): Promise<Project[]> {
    return JSON.parse(await this.company.getProjects());
  }

  async getBatchJobs(): Promise<unknown[]> {
    return JSON.parse(await this.company.getBatchJobs());
  }

  async getTools(): Promise<unknown[]> {
    return JSON.parse(await this.company.getTools());
  }

  async addTool(tool: unknown): Promise<void> {
    await this.company.addTool(JSON.stringify(tool));
  }

  async getAgentContext(agentId: string): Promise<unknown> {
    return JSON.parse(await this.company.getAgentContext(agentId));
  }

  async getAgentMemoryTree(agentId: string): Promise<unknown[]> {
    return JSON.parse(await this.company.getAgentMemoryTree(agentId));
  }

  async getSharedTree(): Promise<unknown[]> {
    return JSON.parse(await this.company.getSharedTree());
  }

  async addAgent(agent: Agent): Promise<void> {
    await this.company.addAgent(JSON.stringify(agent));
  }

  async updateAgent(id: string, agent: Agent): Promise<void> {
    await this.company.updateAgent(id, JSON.stringify(agent));
  }

  async removeAgent(id: string): Promise<void> {
    await this.company.removeAgent(id);
  }

  async addSharedFile(file: unknown): Promise<void> {
    await this.company.addSharedFile(JSON.stringify(file));
  }

  async removeTool(name: string): Promise<void> {
    await this.company.removeTool(name);
  }

  async configureInference(config: unknown): Promise<void> {
    await this.company.configureInference(JSON.stringify(config));
  }

  async queueMessage(agentId: string, message: string): Promise<void> {
    await this.company.queueMessage(agentId, message);
  }

  async sendAgentMessage(
    fromAgentId: string,
    toAgentId: string,
    message: string,
    options?: { channel?: string; threadId?: string }
  ): Promise<AgentMessage> {
    const raw = await this.company.sendAgentMessage(
      fromAgentId,
      toAgentId,
      message,
      options?.channel ?? null,
      options?.threadId ?? null
    );
    return JSON.parse(raw);
  }

  async getMessages(filter?: MessageFilter): Promise<AgentMessage[]> {
    const raw = await this.company.getMessages(filter ? JSON.stringify(filter) : null);
    return JSON.parse(raw);
  }

  async getCostSummary(): Promise<CostSummary> {
    return JSON.parse(await this.company.getCostSummary());
  }

  registerToolExecutor(
    executor: (agentId: string, toolName: string, argsJson: string) => string | Promise<string>
  ): void {
    if (typeof this.company.registerToolDispatcher === 'function') {
      this.company.registerToolDispatcher(
        async (callId: string, agentId: string, toolName: string, argsJson: string) => {
          try {
            const result = await Promise.resolve(executor(agentId, toolName, argsJson));
            const resultStr = typeof result === 'string' ? result : JSON.stringify(result);
            this.company.completeToolCall(callId, resultStr, null);
          } catch (err: any) {
            this.company.completeToolCall(callId, '', err?.message || String(err));
          }
        }
      );
    } else {
      this.company.registerToolExecutor(executor as any);
    }
  }

  async start(): Promise<void> {
    await this.company.start();
  }
}
