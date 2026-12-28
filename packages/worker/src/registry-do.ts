import type { Env } from './types';

function jsonResponse(data: unknown, status = 200): Response {
  return new Response(JSON.stringify(data), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

/**
 * Lightweight SQLite-backed Durable Object that maintains the directory of companies/teams
 * for a self-hosted instance or a multi-tenant hosted platform.
 */
export class CompanyRegistryDurableObject implements DurableObject {
  private readonly ctx: DurableObjectState;

  constructor(ctx: DurableObjectState, _env: Env) {
    this.ctx = ctx;
    this.ctx.blockConcurrencyWhile(async () => {
      this.ctx.storage.sql.exec(`
        CREATE TABLE IF NOT EXISTS companies (
          id TEXT PRIMARY KEY,
          name TEXT NOT NULL,
          created_at INTEGER NOT NULL
        );
      `);
    });
  }

  async fetch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    const path = url.pathname;
    const method = request.method;

    if (method === 'GET' && path === '/api/companies') {
      const rows = this.ctx.storage.sql
        .exec<{ id: string; name: string }>('SELECT id, name FROM companies ORDER BY created_at DESC')
        .toArray();
      return jsonResponse(rows);
    }

    if (method === 'POST' && path === '/api/companies') {
      const body = (await request.json()) as { id?: string; name?: string };
      const id = body.id?.trim() || `company_${crypto.randomUUID().replace(/-/g, '')}`;
      const name = body.name?.trim() || 'Untitled Company';
      this.ctx.storage.sql.exec(
        `INSERT INTO companies (id, name, created_at)
         VALUES (?, ?, ?)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name`,
        id,
        name,
        Math.floor(Date.now() / 1000),
      );
      return jsonResponse({ id, name }, 201);
    }

    const delMatch = path.match(/^\/api\/companies\/([^/]+)$/);
    if (method === 'DELETE' && delMatch) {
      const id = decodeURIComponent(delMatch[1]);
      this.ctx.storage.sql.exec('DELETE FROM companies WHERE id = ?', id);
      return jsonResponse({ ok: true, id });
    }

    return jsonResponse({ error: `Not found: ${method} ${path}` }, 404);
  }
}
