export interface SavedTeamSnapshot {
  company_id: string;
  company_name: string | null;
  agents: unknown[];
  projects: unknown[];
  tools: unknown[];
  issues?: unknown[];
  batch_jobs?: unknown[];
  repository?: unknown | null;
  settings?: Record<string, unknown> | null;
}

const TEAMS_KEY = 'actualised.teams.v1';
const ACTIVE_TEAM_KEY = 'actualised.activeTeamId.v1';

function readStore(): Record<string, SavedTeamSnapshot> {
  if (typeof window === 'undefined' || !window.localStorage) return {};
  try {
    const raw = window.localStorage.getItem(TEAMS_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === 'object' ? parsed : {};
  } catch {
    return {};
  }
}

function writeStore(store: Record<string, SavedTeamSnapshot>): void {
  if (typeof window === 'undefined' || !window.localStorage) return;
  try {
    window.localStorage.setItem(TEAMS_KEY, JSON.stringify(store));
  } catch (err) {
    console.warn('Failed to persist teams to localStorage:', err);
  }
}

export function listSavedTeams(): Array<{ id: string; name: string }> {
  const store = readStore();
  return Object.entries(store).map(([id, snap]) => ({
    id,
    name: snap.company_name ?? 'Untitled Team',
  }));
}

export function getActiveTeamId(): string | undefined {
  if (typeof window === 'undefined' || !window.localStorage) return undefined;
  return window.localStorage.getItem(ACTIVE_TEAM_KEY) ?? undefined;
}

export function setActiveTeamId(id?: string): void {
  if (typeof window === 'undefined' || !window.localStorage) return;
  if (!id) {
    window.localStorage.removeItem(ACTIVE_TEAM_KEY);
  } else {
    window.localStorage.setItem(ACTIVE_TEAM_KEY, id);
  }
}

export function loadTeamSnapshot(id?: string): SavedTeamSnapshot | null {
  const store = readStore();
  const targetId = id ?? getActiveTeamId() ?? Object.keys(store)[0];
  if (!targetId) return null;
  return store[targetId] ?? null;
}

export function saveTeamSnapshot(snapshot: SavedTeamSnapshot): void {
  if (!snapshot.company_id) return;
  const store = readStore();
  store[snapshot.company_id] = snapshot;
  writeStore(store);
  setActiveTeamId(snapshot.company_id);
}

export function deleteSavedTeam(id: string): void {
  const store = readStore();
  delete store[id];
  writeStore(store);
  if (getActiveTeamId() === id) {
    const remaining = Object.keys(store)[0];
    setActiveTeamId(remaining);
  }
}
