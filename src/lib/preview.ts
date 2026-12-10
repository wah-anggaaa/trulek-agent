import {
  validModel,
  validCustom,
  PROVIDERS,
  validSessionTitle,
  type Entry,
  type Locale,
  type Project,
  type WorkspaceBridge,
  type ProviderConfig,
  type Session,
} from './contracts'
// Synthetic, in-memory fixtures ONLY. No filesystem, localStorage or network access.
const project: Project = { id: 'sample-loka', name: 'loka-site', path: '/contoh/loka-site' }
const content: Record<string, string> = {
  'README.md':
    '# Loka\n\nA small place for considered ideas.\n\n## The project\n\nLoka is a fictional studio website, used here as a\nsample workspace for the TRULEK file reader.\n\nEverything you see is synthetic data in memory.\nNo files on your device are read or changed.\n\n## Structure\n\n  src/         Application source\n  public/      Static assets\n  README.md    You are here\n\n## Principles\n\n- Start small.\n- Make space for clarity.\n- Leave things better than you found them.\n',
  'package.json':
    '{\n  "name": "loka-site",\n  "private": true,\n  "version": "0.1.0",\n  "description": "Synthetic TRULEK UI fixture"\n}\n',
  '.gitignore': 'node_modules/\ndist/\n.env\n',
  'src/App.tsx':
    'export function App() {\n  return (\n    <main>\n      <p>Independent design studio</p>\n      <h1>Ideas deserve a little room.</h1>\n    </main>\n  )\n}\n',
  'src/styles.css':
    ':root {\n  color: #e7e1d8;\n  background: #171614;\n  font-family: system-ui, sans-serif;\n}\n',
}
export function createPreviewBridge(): WorkspaceBridge {
  let opened = false
  let locale: Locale = 'id'
  let config: ProviderConfig | null = null
  const sessions: Session[] = []
  return {
    environment: 'fixture',
    terminalStart: async () => {
      throw { code: 'unavailable' }
    },
    terminalList: async () => [],
    terminalPoll: async () => {
      throw { code: 'unavailable' }
    },
    terminalInput: async () => {
      throw { code: 'unavailable' }
    },
    terminalResize: async () => {
      throw { code: 'unavailable' }
    },
    terminalClose: async () => {
      throw { code: 'unavailable' }
    },
    projectChanges: async () => {
      throw { code: 'unavailable' }
    },
    openProjectPreview: async () => {
      throw { code: 'unavailable' }
    },
    shellSettings: async () => ({
      preferences: { terminal: { shell: 'auto' }, agent: { shell: 'auto' } },
      options: [],
      terminal: { path: null, dialect: null },
      agent: { path: null, dialect: null },
    }),
    setShellPreferences: async () => {
      throw { code: 'unavailable' }
    },
    pickShellExecutable: async () => {
      throw { code: 'unavailable' }
    },
    fetchModels: async () => {
      throw { code: 'provider_unavailable' }
    },
    credentialPolicy: async () => ({ enabled: false, maxBytes: 2560, backend: 'unavailable' }),
    replaceProviderKey: async () => {
      throw { code: 'credential_unavailable' }
    },
    deleteProviderKey: async () => {
      throw { code: 'credential_unavailable' }
    },
    startTurn: async () => {
      throw { code: 'provider_unavailable' }
    },
    pollTurn: async () => {
      throw { code: 'not_found' }
    },
    stopTurn: async () => false,
    acknowledgeTurn: async () => {
      throw { code: 'not_found' }
    },
    pendingTurns: async () => [],
    snapshot: async () => ({
      locale,
      projects: opened ? [project] : [],
      lastProjectId: opened ? project.id : null,
    }),
    pickWorkspace: async () => {
      opened = true
      return project
    },
    activateRecent: async (id) => {
      if (id !== project.id || !opened) throw { code: 'not_found' }
      return project
    },
    listDirectory: async (id, path) => {
      if (!opened || id !== project.id) throw { code: 'outside_workspace' }
      const rows: Record<string, Entry[]> = {
        '': [
          { name: 'public', path: 'public', kind: 'directory' },
          { name: 'src', path: 'src', kind: 'directory' },
          { name: '.gitignore', path: '.gitignore', kind: 'file' },
          { name: 'package.json', path: 'package.json', kind: 'file' },
          { name: 'README.md', path: 'README.md', kind: 'file' },
          { name: 'studio.png', path: 'studio.png', kind: 'file' },
        ],
        src: [
          { name: 'App.tsx', path: 'src/App.tsx', kind: 'file' },
          { name: 'styles.css', path: 'src/styles.css', kind: 'file' },
        ],
        public: [],
      }
      if (!(path in rows)) throw { code: 'not_found' }
      return rows[path]
    },
    readText: async (id, path) => {
      if (!opened || id !== project.id) throw { code: 'outside_workspace' }
      if (path === 'studio.png') throw { code: 'binary_file' }
      if (!(path in content)) throw { code: 'not_found' }
      return { path, content: content[path], bytes: new TextEncoder().encode(content[path]).length }
    },
    providerStatus: async () => ({
      config: config && { ...config },
      liveEnabled: false,
      blocked: false,
      closed: false,
      recoveredTurns: 0,
      pendingTickets: 0,
    }),
    setProviderConfig: async (next) => {
      if (
        !PROVIDERS.some((p) => p.id === next.preset) ||
        (next.preset === 'custom' ? !validCustom(next.custom) : next.custom !== undefined) ||
        !validModel(next.model)
      )
        throw { code: 'invalid_request' }
      config = { ...next }
    },
    clearProviderConfig: async () => {
      config = null
    },
    createSession: async (input) => {
      if (
        !validSessionTitle(input.title) ||
        !['id', 'en'].includes(input.locale) ||
        input.accessMode !== 'read_only'
      )
        throw { code: 'invalid_request' }
      if (input.projectId !== null && (!opened || input.projectId !== project.id))
        throw { code: 'not_found' }
      const session: Session = {
        id: crypto.randomUUID(),
        projectId: input.projectId,
        title: input.title.trim(),
        locale: input.locale,
        backend: 'disabled',
        accessMode: 'read_only',
      }
      sessions.unshift(session)
      return { ...session }
    },
    listSessions: async (projectId, offset) => {
      if (projectId !== null && (!opened || projectId !== project.id)) throw { code: 'not_found' }
      return sessions
        .filter((s) => s.projectId === projectId)
        .slice(offset, offset + 50)
        .map((s) => ({ ...s }))
    },
    listTurns: async (sessionId) => {
      if (!sessions.some((s) => s.id === sessionId)) throw { code: 'not_found' }
      return [] // No generated assistant replies, even in the explicit sample preview.
    },
    setLocale: async (value) => {
      locale = value
    },
  }
}
