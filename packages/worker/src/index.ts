import { CompanyDurableObject } from './company-do';
import { CompanyRegistryDurableObject } from './registry-do';
import type { Env } from './types';

export { CompanyDurableObject, CompanyRegistryDurableObject };

function corsHeaders(request: Request): Headers {
  const origin = request.headers.get('Origin') ?? '*';
  return new Headers({
    'Access-Control-Allow-Origin': origin,
    'Access-Control-Allow-Methods': 'GET, POST, PUT, DELETE, OPTIONS',
    'Access-Control-Allow-Headers': 'Content-Type, Authorization, X-Company-ID',
    'Access-Control-Allow-Credentials': 'true',
  });
}

function withCors(request: Request, response: Response): Response {
  const headers = new Headers(response.headers);
  for (const [k, v] of corsHeaders(request).entries()) {
    headers.set(k, v);
  }
  return new Response(response.body, {
    status: response.status,
    statusText: response.statusText,
    headers,
  });
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    if (request.method === 'OPTIONS') {
      return new Response(null, { status: 204, headers: corsHeaders(request) });
    }

    if (env.API_AUTH_TOKEN) {
      const authHeader = request.headers.get('Authorization');
      if (authHeader !== `Bearer ${env.API_AUTH_TOKEN}`) {
        return withCors(
          request,
          new Response(JSON.stringify({ error: 'Unauthorized' }), {
            status: 401,
            headers: { 'Content-Type': 'application/json' },
          }),
        );
      }
    }

    const url = new URL(request.url);
    const registryStub = env.COMPANY_REGISTRY.get(env.COMPANY_REGISTRY.idFromName('global'));

    // Health check
    if (url.pathname === '/health') {
      return withCors(
        request,
        new Response(JSON.stringify({ ok: true, runtime: 'workerd' }), {
          headers: { 'Content-Type': 'application/json' },
        }),
      );
    }

    // Company directory routes
    if (url.pathname === '/api/companies' || url.pathname.startsWith('/api/companies/')) {
      const res = await registryStub.fetch(request);
      return withCors(request, res);
    }

    // Founding a new company registers it in the registry and initializes its dedicated Durable Object
    if (request.method === 'POST' && url.pathname === '/api/company') {
      const body = (await request.json()) as { name?: string; id?: string };
      const companyId =
        request.headers.get('X-Company-ID') ||
        body.id ||
        `company_${crypto.randomUUID().replace(/-/g, '')}`;

      await registryStub.fetch(
        new Request(new URL('/api/companies', url), {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ id: companyId, name: body.name ?? 'Untitled Company' }),
        }),
      );

      const teamStub = env.COMPANY_TEAM.get(env.COMPANY_TEAM.idFromName(companyId));
      const res = await teamStub.fetch(
        new Request(request.url, {
          method: 'POST',
          headers: {
            'Content-Type': 'application/json',
            'X-Company-ID': companyId,
          },
          body: JSON.stringify(body),
        }),
      );
      return withCors(request, res);
    }

    // Route all team-scoped API calls directly to that team's Durable Object
    const companyId = request.headers.get('X-Company-ID') || url.searchParams.get('companyId') || 'default';
    const teamStub = env.COMPANY_TEAM.get(env.COMPANY_TEAM.idFromName(companyId));
    const forwarded = new Request(request, {
      headers: {
        ...Object.fromEntries(request.headers.entries()),
        'X-Company-ID': companyId,
      },
    });
    const res = await teamStub.fetch(forwarded);
    return withCors(request, res);
  },
};
