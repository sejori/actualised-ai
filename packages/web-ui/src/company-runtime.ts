import initWasm, { OrchestratorWasm } from './wasm/actualised_core_wasm.js';
import { RemoteOrchestrator } from './remote-orchestrator.js';
import {
  deleteSavedTeam,
  getActiveTeamId,
  listSavedTeams,
  loadTeamSnapshot,
  saveTeamSnapshot,
  setActiveTeamId,
  type SavedTeamSnapshot,
} from './local-storage-store.js';

export type SetupOrchestrator = OrchestratorWasm | RemoteOrchestrator;
const USE_REMOTE = import.meta.env.VITE_ORCHESTRATOR_MODE === 'remote';

const MUTATING_METHODS = new Set([
  'found_company',
  'add_agent',
  'update_agent',
  'remove_agent',
  'add_project',
  'add_tool',
  'update_tool',
  'remove_tool',
  'update_company_settings',
  'send_agent_message',
  'run_orchestrator',
]);

function extractSnapshot(wasm: OrchestratorWasm, fallbackId: string): SavedTeamSnapshot {
  const anyWasm = wasm as unknown as { export_snapshot?: () => string };
  if (typeof anyWasm.export_snapshot === 'function') {
    const parsed = JSON.parse(anyWasm.export_snapshot()) as SavedTeamSnapshot;
    return {
      ...parsed,
      company_id: parsed.company_id || fallbackId,
    };
  }
  return {
    company_id: fallbackId,
    company_name: wasm.get_company_name() ?? null,
    agents: (wasm.get_agents() as unknown[]) ?? [],
    projects: (wasm.get_projects() as unknown[]) ?? [],
    tools: (wasm.get_tools() as unknown[]) ?? [],
  };
}

function wrapWithLocalStoragePersistence(wasm: OrchestratorWasm, teamId: string): OrchestratorWasm {
  return new Proxy(wasm, {
    get(target, prop, receiver) {
      const value = Reflect.get(target, prop, receiver);
      if (typeof value !== 'function') return value;
      if (typeof prop === 'string' && MUTATING_METHODS.has(prop)) {
        return async (...args: unknown[]) => {
          const result = await value.apply(target, args);
          const snap = extractSnapshot(target, teamId);
          if (snap.company_name) {
            saveTeamSnapshot(snap);
          }
          return result;
        };
      }
      return value.bind(target);
    },
  });
}

export async function createOrchestrator(existing?: SetupOrchestrator) {
  if (existing) return existing;
  if (USE_REMOTE) {
    return RemoteOrchestrator.init();
  }
  await initWasm();
  const saved = loadTeamSnapshot();
  const teamId = saved?.company_id ?? getActiveTeamId() ?? `team_${crypto.randomUUID().replace(/-/g, '')}`;

  const anyWasmClass = OrchestratorWasm as unknown as {
    from_snapshot?: (json: string) => OrchestratorWasm;
  };
  let instance: OrchestratorWasm;
  if (saved && typeof anyWasmClass.from_snapshot === 'function') {
    instance = anyWasmClass.from_snapshot(JSON.stringify(saved));
  } else {
    instance = await OrchestratorWasm.init();
  }
  return wrapWithLocalStoragePersistence(instance, teamId);
}

export async function signup(email: string, pass: string) {
  if (USE_REMOTE) {
    await RemoteOrchestrator.signup(email, pass);
  }
}

export async function signin(email: string, pass: string) {
  if (USE_REMOTE) {
    await RemoteOrchestrator.signin(email, pass);
  }
}

export async function inspectCompany() {
  if (USE_REMOTE) {
    try {
      const orchestrator = await RemoteOrchestrator.init();
      return { name: orchestrator.get_company_name() ?? null, orchestrator };
    } catch {
      return { name: null, orchestrator: undefined };
    }
  }
  const orchestrator = await createOrchestrator() as OrchestratorWasm;
  return { name: orchestrator.get_company_name() ?? null, orchestrator };
}

export async function foundCompany(name: string, orchestrator?: SetupOrchestrator) {
  if (USE_REMOTE && !orchestrator) {
    orchestrator = await RemoteOrchestrator.foundCompany(name);
    return orchestrator;
  }
  if (!orchestrator) throw new Error('Orchestrator not ready');
  await orchestrator.found_company(name);
  return orchestrator;
}

export async function getCompanies() {
  if (USE_REMOTE) return RemoteOrchestrator.getCompanies();
  return listSavedTeams();
}

export async function deleteCompany(id: string) {
  if (USE_REMOTE) return RemoteOrchestrator.deleteCompany(id);
  deleteSavedTeam(id);
}

export function setActiveCompanyId(id?: string) {
  if (USE_REMOTE) {
    RemoteOrchestrator.activeCompanyId = id;
    return;
  }
  setActiveTeamId(id);
}
