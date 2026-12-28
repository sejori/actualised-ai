# `@actualised-ai/worker` — Portable `workerd` & Cloudflare Durable Objects Runtime

Each Actualised.ai team/company runs as an isolated **SQLite-backed Durable Object** (`CompanyDurableObject`). There is no external database (like SurrealDB) to provision or maintain.

## Deployment Modes

### 1. Browser-Only Demo (`localStorage`)
In `packages/web-ui`, the Rust core compiles to WASM and runs directly in the browser tab. Teams are serialized as JSON snapshots into `localStorage` (`actualised.teams.v1`) and automatically restored when the tab reopens.

### 2. Self-Hosted Open Source (`workerd` on a Single CPU Node or Cluster)
Run on any machine or container using `workerd` (which now includes `celld`'s clustering and S3-backed Durable Object persistence):

```bash
cd packages/worker
pnpm install
pnpm run serve:workerd
```

Or with Docker:

```bash
docker build -t actualised-worker packages/worker
docker run -p 8787:8787 -v $(pwd)/worker-data:/data actualised-worker
```

### 3. Cloudflare Workers (Personal Account or Hosted Multi-Tenant Platform)
Deploy the exact same codebase to your own Cloudflare account—or run it as the multi-tenant backend for hosted Actualised.ai customers:

```bash
cd packages/worker
pnpm run deploy
```

Set `VITE_ORCHESTRATOR_MODE=remote` in `packages/web-ui` and point `/api/*` at your deployed worker URL.
