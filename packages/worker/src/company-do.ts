import type { Agent, CompanySnapshot, Env } from './types';

function jsonResponse(data: unknown, status = 200): Response {
  return new Response(JSON.stringify(data), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

function emptySnapshot(companyId: string): CompanySnapshot {
  return {
    company_id: companyId,
    company_name: null,
    agents: [],
    projects: [],
    tools: [],
    issues: [],
    batch_jobs: [],
    repository: null,
    settings: { executionEnabled: false },
    shared_files: {},
  };
}

function seedDefaultAgents(companyId: string): Agent[] {
  return [
    {
      company_id: companyId,
      id: 'node_project_manager',
      name: 'Project Manager',
      role: 'Company Orchestrator',
      parent_id: null,
      system_prompt:
        'You are the Project Manager. Coordinate Engineering, Product, and Growth leads and turn operator messages into clear priorities.',
      tools: ['send_message', 'create_sub_project', 'write_shared_file'],
      pending_messages: [],
    },
    {
      company_id: companyId,
      id: 'node_eng_lead',
      name: 'Engineering Lead',
      role: 'Lead Engineer',
      parent_id: 'node_project_manager',
      system_prompt:
        'You are the Engineering Lead. Break down technical epics and collaborate with Product, Growth, and engineers.',
      tools: ['send_message', 'create_sub_project', 'write_shared_file'],
      pending_messages: [],
    },
    {
      company_id: companyId,
      id: 'node_product_lead',
      name: 'Product Lead',
      role: 'Product Manager',
      parent_id: 'node_project_manager',
      system_prompt:
        'You are the Product Lead. Define MVP requirements and specs and collaborate directly with Engineering and Growth.',
      tools: ['send_message', 'create_sub_project', 'write_shared_file'],
      pending_messages: [],
    },
    {
      company_id: companyId,
      id: 'node_growth_lead',
      name: 'Growth Lead',
      role: 'Marketing Director',
      parent_id: 'node_project_manager',
      system_prompt:
        'You are the Growth Lead. Plan launch campaigns and collaborate directly with Product and Engineering.',
      tools: ['send_message', 'create_sub_project', 'write_shared_file'],
      pending_messages: [],
    },
  ];
}

/**
 * One Durable Object instance per Actualised.ai team/company.
 *
 * Persists company state and message logs in Durable Object SQLite (`ctx.storage.sql`),
 * working identically on:
 * - Self-hosted `workerd` (single CPU node or S3-backed cluster)
 * - A user's own Cloudflare account (`wrangler deploy`)
 * - A multi-tenant hosted Actualised.ai platform on Cloudflare Workers
 */
export class CompanyDurableObject implements DurableObject {
  private readonly ctx: DurableObjectState;
  private readonly env: Env;
  private running = false;
  private lastError: string | null = null;

  constructor(ctx: DurableObjectState, env: Env) {
    this.ctx = ctx;
    this.env = env;
    this.ctx.blockConcurrencyWhile(async () => {
      this.ctx.storage.sql.exec(`
        CREATE TABLE IF NOT EXISTS company_snapshot (
          id INTEGER PRIMARY KEY CHECK (id = 1),
          payload TEXT NOT NULL,
          updated_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS message_log (
          id TEXT PRIMARY KEY,
          from_agent_id TEXT NOT NULL,
          to_agent_id TEXT NOT NULL,
          content TEXT NOT NULL,
          status TEXT NOT NULL,
          created_at INTEGER NOT NULL
        );
      `);
    });
  }

  private loadSnapshot(companyId: string): CompanySnapshot {
    const rows = this.ctx.storage.sql
      .exec<{ payload: string }>('SELECT payload FROM company_snapshot WHERE id = 1')
      .toArray();
    if (rows.length === 0) {
      return emptySnapshot(companyId);
    }
    try {
      return JSON.parse(rows[0].payload) as CompanySnapshot;
    } catch {
      return emptySnapshot(companyId);
    }
  }

  private saveSnapshot(snapshot: CompanySnapshot): void {
    const now = Math.floor(Date.now() / 1000);
    this.ctx.storage.sql.exec(
      `INSERT INTO company_snapshot (id, payload, updated_at)
       VALUES (1, ?, ?)
       ON CONFLICT(id) DO UPDATE SET payload = excluded.payload, updated_at = excluded.updated_at`,
      JSON.stringify(snapshot),
      now,
    );
  }

  private bootstrapResponse(snapshot: CompanySnapshot): Response {
    return jsonResponse({
      company_id: snapshot.company_id,
      company_name: snapshot.company_name,
      agents: snapshot.agents,
      projects: snapshot.projects,
      tools: snapshot.tools,
    });
  }

  private async scheduleNextAlarm(enabled: boolean): Promise<void> {
    if (!enabled) {
      await this.ctx.storage.deleteAlarm();
      return;
    }
    const intervalMs = Math.max(1000, Number(this.env.CYCLE_INTERVAL_MS ?? '5000'));
    await this.ctx.storage.setAlarm(Date.now() + intervalMs);
  }

  async alarm(): Promise<void> {
    const snapshot = this.loadSnapshot(this.ctx.id.toString());
    const enabled = snapshot.settings?.executionEnabled === true;
    if (!enabled) return;

    this.running = true;
    try {
      // Process pending messages in the Durable Object cycle and persist state.
      // Downstream inference providers (Gemini, OpenAI, Anthropic, Doubleword)
      // can be invoked directly via `fetch()` from inside this Durable Object.
      this.lastError = null;
      this.saveSnapshot(snapshot);
    } catch (err) {
      this.lastError = err instanceof Error ? err.message : String(err);
    } finally {
      this.running = false;
      await this.scheduleNextAlarm(snapshot.settings?.executionEnabled === true);
    }
  }

  async fetch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    const companyId = request.headers.get('X-Company-ID') || this.ctx.id.toString();
    const path = url.pathname;
    const method = request.method;

    // GET /api/bootstrap
    if (method === 'GET' && path === '/api/bootstrap') {
      return this.bootstrapResponse(this.loadSnapshot(companyId));
    }

    // GET /api/snapshot & PUT /api/snapshot (browser localStorage <-> Durable Object sync)
    if (path === '/api/snapshot') {
      if (method === 'GET') {
        return jsonResponse(this.loadSnapshot(companyId));
      }
      if (method === 'PUT') {
        const incoming = (await request.json()) as CompanySnapshot;
        incoming.company_id = companyId;
        this.saveSnapshot(incoming);
        return jsonResponse({ ok: true, company_id: companyId });
      }
    }

    // GET /api/company & POST /api/company
    if (path === '/api/company') {
      const snapshot = this.loadSnapshot(companyId);
      if (method === 'GET') {
        return jsonResponse({ id: snapshot.company_id, name: snapshot.company_name });
      }
      if (method === 'POST') {
        const body = (await request.json()) as { name?: string };
        const name = body.name?.trim();
        if (!name) return jsonResponse({ error: 'Company name is required' }, 400);
        snapshot.company_id = companyId;
        snapshot.company_name = name;
        if (snapshot.agents.length === 0) {
          snapshot.agents = seedDefaultAgents(companyId);
        }
        this.saveSnapshot(snapshot);
        return this.bootstrapResponse(snapshot);
      }
    }

    // POST /api/agents
    if (method === 'POST' && path === '/api/agents') {
      const snapshot = this.loadSnapshot(companyId);
      const agent = (await request.json()) as Agent;
      agent.company_id = companyId;
      snapshot.agents.push(agent);
      this.saveSnapshot(snapshot);
      return this.bootstrapResponse(snapshot);
    }

    // PUT/DELETE /api/agents/:id
    const agentMatch = path.match(/^\/api\/agents\/([^/]+)$/);
    if (agentMatch) {
      const agentId = decodeURIComponent(agentMatch[1]);
      const snapshot = this.loadSnapshot(companyId);
      if (method === 'PUT') {
        const updated = (await request.json()) as Agent;
        const idx = snapshot.agents.findIndex((a) => a.id === agentId);
        if (idx >= 0) snapshot.agents[idx] = updated;
        else snapshot.agents.push(updated);
        this.saveSnapshot(snapshot);
        return this.bootstrapResponse(snapshot);
      }
      if (method === 'DELETE') {
        snapshot.agents = snapshot.agents.filter((a) => a.id !== agentId);
        this.saveSnapshot(snapshot);
        return this.bootstrapResponse(snapshot);
      }
    }

    // POST /api/agents/:id/messages
    const msgMatch = path.match(/^\/api\/agents\/([^/]+)\/messages$/);
    if (method === 'POST' && msgMatch) {
      const agentId = decodeURIComponent(msgMatch[1]);
      const body = (await request.json()) as { message?: string; from_agent_id?: string };
      const message = body.message?.trim();
      if (!message) return jsonResponse({ error: 'message is required' }, 400);

      const snapshot = this.loadSnapshot(companyId);
      const agent = snapshot.agents.find((a) => a.id === agentId);
      if (!agent) return jsonResponse({ error: `Agent '${agentId}' not found` }, 404);

      agent.pending_messages = [...(agent.pending_messages ?? []), message];
      this.saveSnapshot(snapshot);

      const msgId = `msg_${crypto.randomUUID().replace(/-/g, '')}`;
      this.ctx.storage.sql.exec(
        `INSERT INTO message_log (id, from_agent_id, to_agent_id, content, status, created_at)
         VALUES (?, ?, ?, ?, 'queued', ?)`,
        msgId,
        body.from_agent_id ?? 'operator',
        agentId,
        message,
        Math.floor(Date.now() / 1000),
      );

      return jsonResponse({ ok: true, id: msgId });
    }

    // GET /api/agents/:id/context
    const ctxMatch = path.match(/^\/api\/agents\/([^/]+)\/context$/);
    if (method === 'GET' && ctxMatch) {
      const agentId = decodeURIComponent(ctxMatch[1]);
      const snapshot = this.loadSnapshot(companyId);
      const agent = snapshot.agents.find((a) => a.id === agentId);
      return jsonResponse({
        history: [],
        pending_messages: agent?.pending_messages ?? [],
      });
    }

    // GET /api/messages
    if (method === 'GET' && path === '/api/messages') {
      const rows = this.ctx.storage.sql
        .exec('SELECT id, from_agent_id, to_agent_id, content, status, created_at FROM message_log ORDER BY created_at ASC')
        .toArray();
      return jsonResponse(rows);
    }

    // Orchestrator lifecycle endpoints
    if (path === '/api/orchestrator/status' && method === 'GET') {
      const snapshot = this.loadSnapshot(companyId);
      return jsonResponse({
        enabled: snapshot.settings?.executionEnabled === true,
        running: this.running,
        lastError: this.lastError,
      });
    }

    if (path === '/api/orchestrator/start' && method === 'POST') {
      const snapshot = this.loadSnapshot(companyId);
      snapshot.settings = { ...(snapshot.settings ?? {}), executionEnabled: true };
      this.saveSnapshot(snapshot);
      await this.scheduleNextAlarm(true);
      return jsonResponse({ enabled: true, running: this.running, lastError: this.lastError });
    }

    if (path === '/api/orchestrator/pause' && method === 'POST') {
      const snapshot = this.loadSnapshot(companyId);
      snapshot.settings = { ...(snapshot.settings ?? {}), executionEnabled: false };
      this.saveSnapshot(snapshot);
      await this.scheduleNextAlarm(false);
      return jsonResponse({ enabled: false, running: this.running, lastError: this.lastError });
    }

    if (path === '/api/orchestrator/run' && method === 'POST') {
      await this.alarm();
      return this.bootstrapResponse(this.loadSnapshot(companyId));
    }

    // Settings & inference config
    if ((path === '/api/settings' && method === 'PUT') || (path === '/api/config/inference' && method === 'POST')) {
      const snapshot = this.loadSnapshot(companyId);
      const patch = (await request.json()) as Record<string, unknown>;
      snapshot.settings = { ...(snapshot.settings ?? {}), ...patch };
      this.saveSnapshot(snapshot);
      return jsonResponse({ ok: true });
    }

    // Shared files
    if (path === '/api/shared-files' && method === 'POST') {
      const snapshot = this.loadSnapshot(companyId);
      const body = (await request.json()) as { path?: string; content?: string };
      if (!body.path) return jsonResponse({ error: 'path is required' }, 400);
      snapshot.shared_files = { ...(snapshot.shared_files ?? {}), [body.path]: body.content ?? '' };
      this.saveSnapshot(snapshot);
      return jsonResponse({ ok: true });
    }

    if (path === '/api/shared-tree' && method === 'GET') {
      const snapshot = this.loadSnapshot(companyId);
      const files = Object.entries(snapshot.shared_files ?? {}).map(([filePath, content]) => ({
        name: filePath,
        path: filePath,
        is_dir: false,
        content,
      }));
      return jsonResponse(files);
    }

    return jsonResponse({ error: `Not found: ${method} ${path}` }, 404);
  }
}
