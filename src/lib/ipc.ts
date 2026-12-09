import { invoke, isTauri } from '@tauri-apps/api/core'
import type { Entry, Locale, Project, Snapshot, TextFile, WorkspaceBridge } from './contracts'

const nativeBridge: WorkspaceBridge = {
  environment: 'native',
  snapshot: () => invoke<Snapshot>('snapshot'),
  pickWorkspace: () => invoke<Project | null>('pick_workspace'),
  activateRecent: (id) => invoke<Project>('activate_recent', { id }),
  listDirectory: (projectId, path) => invoke<Entry[]>('list_directory', { projectId, path }),
  readText: (projectId, path) => invoke<TextFile>('read_text', { projectId, path }),
  setLocale: (locale: Locale) => invoke<void>('set_locale', { locale }),
}
const unavailable = async (): Promise<never> => {
  throw { code: 'unavailable' }
}
export async function createBridge(): Promise<WorkspaceBridge> {
  if (isTauri()) return nativeBridge
  // Explicitly opt-in, development-only. Production never fabricates native success.
  if (import.meta.env.DEV && import.meta.env.VITE_ENABLE_PREVIEW_FIXTURES === '1') {
    const { createPreviewBridge } = await import('./preview')
    return createPreviewBridge()
  }
  return {
    environment: 'unavailable',
    snapshot: async () => ({ locale: 'id', projects: [], lastProjectId: null }),
    pickWorkspace: unavailable,
    activateRecent: unavailable,
    listDirectory: unavailable,
    readText: unavailable,
    setLocale: unavailable,
  }
}
