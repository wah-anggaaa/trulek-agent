import {
  validModel,
  validInput,
  type Turn,
  type DemoDiff,
  type TurnEvent,
  type TurnTicket,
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
const initialContent: Record<string, string> = {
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
export function createPreviewBridge(
  fileChatDemo = false,
  now = () => performance.now(),
): WorkspaceBridge {
  const content = new Map(Object.entries(initialContent))
  const proposals = new Map<
    string,
    { sessionId: string; before: string; after: string; applied: boolean }
  >()
  let opened = false
  let locale: Locale = 'id'
  let config: ProviderConfig | null = null
  const sessions: Session[] = []
  const demoTurns: Turn[] = []
  const tickMs = 180
  let ticket: {
    turn: Turn
    chunks: string[]
    startedAt: number
    emitted: number
    started: boolean
    awaitingRead: boolean
    wantsDiff: boolean
    diff?: DemoDiff
    edit?: { before: string; after: string }
  } | null = null
  function matchingTicket({ sessionId, turnId }: TurnTicket) {
    return ticket?.turn.id === turnId && ticket.turn.sessionId === sessionId ? ticket : null
  }
  function finish(turn: Turn, cancelled: boolean) {
    turn.state = cancelled ? 'cancelled' : 'completed'
    turn.errorCode = cancelled ? 'cancelled' : null
    demoTurns.push({ ...turn })
  }
  return {
    fileChatDemo,
    environment: 'fixture',
    getActivity: async () => [],
    clearActivity: async () => {},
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
    startTurn: async (sessionId, userText) => {
      if (!fileChatDemo) throw { code: 'provider_unavailable' }
      if (
        ticket ||
        !validInput(userText) ||
        !sessions.some((s) => s.id === sessionId && s.projectId === project.id)
      )
        throw { code: 'invalid_request' }
      const assistantText =
        locale === 'id'
          ? 'Simulasi (bukan jawaban AI): README.md memperkenalkan Loka, sebuah situs studio fiktif. File ini menjelaskan struktur proyek: src/ untuk kode dan public/ untuk aset statis.'
          : 'Simulation (not an AI reply): README.md introduces Loka, a fictional studio site. It describes src/ for code and public/ for static assets.'
      const expectedFile = JSON.stringify({ name: 'README.md', content: content.get('README.md')! })
      const attached = userText.endsWith(`[${expectedFile}]`)
      const wantsDiff = !attached && userText.trimStart().startsWith('/diff ')
      const turn: Turn = {
        id: crypto.randomUUID(),
        sessionId,
        userText,
        ordinal: demoTurns.filter((row) => row.sessionId === sessionId).length + 1,
        state: 'running',
        errorCode: null,
        assistantText: '',
      }
      ticket = {
        turn,
        chunks: attached ? (assistantText.match(/.{1,16}/gu) ?? []) : [],
        awaitingRead: !attached,
        wantsDiff,
        startedAt: now(),
        emitted: 0,
        started: false,
      }
      return { sessionId, turnId: turn.id }
    },
    pollTurn: async (key) => {
      const job = matchingTicket(key)
      if (!job) throw { code: 'not_found' }
      const { turn } = job
      if (turn.state !== 'running')
        return {
          events: [],
          outcome: { status: 'finished', turn: { ...turn } },
          demoDiff: turn.state === 'completed' ? job.diff : undefined,
        }
      const events: TurnEvent[] = []
      if (!job.started) {
        events.push({ ...key, sequence: 1, kind: { type: 'turn_started' } })
        job.started = true
      }
      if (job.awaitingRead) return { events, outcome: null, demoReadPath: 'README.md' }
      const ready = Math.min(job.chunks.length, Math.floor((now() - job.startedAt) / tickMs))
      while (job.emitted < ready) {
        const text = job.chunks[job.emitted++]
        turn.assistantText += text
        events.push({ ...key, sequence: job.emitted + 1, kind: { type: 'text_delta', text } })
      }
      if (job.emitted < job.chunks.length) return { events, outcome: null }
      finish(turn, false)
      if (job.edit) {
        proposals.set(turn.id, { ...job.edit, sessionId: turn.sessionId, applied: false })
        for (const id of proposals.keys()) {
          if (proposals.size <= 8) break
          proposals.delete(id)
        }
      }
      events.push({ ...key, sequence: job.emitted + 2, kind: { type: 'turn_completed' } })
      return { events, outcome: { status: 'finished', turn: { ...turn } }, demoDiff: job.diff }
    },
    decideDemoRead: async (key, approve) => {
      const job = matchingTicket(key)
      if (!fileChatDemo || !job?.awaitingRead || job.turn.state !== 'running') return false
      job.awaitingRead = false
      job.startedAt = now()
      let reply: string
      if (!approve) {
        reply =
          locale === 'id'
            ? 'Simulasi: izin ditolak. README.md tidak dibaca.'
            : 'Simulation: permission denied. README.md was not read.'
      } else {
        // This is the synthetic workspace only. Retrieve the file after the decision.
        const readme = content.get('README.md')!
        if (job.wantsDiff && readme.startsWith('# Loka\n')) {
          job.edit = { before: readme, after: '# Loka Studio' + readme.slice('# Loka'.length) }
          job.diff = {
            path: 'README.md',
            patch:
              '--- a/README.md\n+++ b/README.md\n@@ -1,3 +1,3 @@\n-# Loka\n+# Loka Studio\n \n A small place for considered ideas.',
          }
          reply =
            locale === 'id'
              ? 'Simulasi: usulan judul README.md siap ditinjau. Tidak ada file yang diubah.'
              : 'Simulation: README.md title proposal is ready for review. No file was changed.'
        } else {
          const title = readme.split('\n', 1)[0].replace(/^# /, '')
          reply =
            locale === 'id'
              ? `Simulasi: README.md dibaca. Judulnya ${title}; proyek ini adalah situs studio fiktif.`
              : `Simulation: README.md was read. Its title is ${title}; this is a fictional studio site.`
        }
      }
      job.chunks = reply.match(/.{1,16}/gu) ?? []
      return true
    },
    applyDemoDiff: async ({ sessionId, turnId }) => {
      const edit = proposals.get(turnId)
      if (!fileChatDemo || !edit || edit.sessionId !== sessionId || edit.applied)
        return 'unavailable'
      if (content.get('README.md') !== edit.before) return 'stale'
      content.set('README.md', edit.after)
      edit.applied = true
      return 'applied'
    },
    checkDemoDiff: async ({ sessionId, turnId }) => {
      const edit = proposals.get(turnId)
      if (!fileChatDemo || !edit?.applied || edit.sessionId !== sessionId) return 'unavailable'
      const readme = content.get('README.md')
      return readme === edit.after && readme.startsWith('# Loka Studio\n') ? 'passed' : 'failed'
    },
    stopTurn: async (key) => {
      const job = matchingTicket(key)
      if (!job || job.turn.state !== 'running') return false
      finish(job.turn, true)
      return true
    },
    acknowledgeTurn: async (key) => {
      const job = matchingTicket(key)
      if (!job) throw { code: 'not_found' }
      if (job.turn.state === 'running') throw { code: 'invalid_state' }
      ticket = null
    },
    pendingTurns: async () =>
      ticket ? [{ sessionId: ticket.turn.sessionId, turnId: ticket.turn.id }] : [],
    snapshot: async () => ({
      locale,
      projects: opened ? [project] : [],
      lastProjectId: opened ? project.id : null,
    }),
    pickWorkspace: async () => {
      if (fileChatDemo && !opened)
        sessions.push({
          id: 'sample-file-chat',
          projectId: project.id,
          title: 'Demo README',
          locale,
          backend: 'disabled',
          accessMode: 'read_only',
        })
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
      return { entries: rows[path], truncated: false, skippedEntries: 0 }
    },
    readText: async (id, path) => {
      if (!opened || id !== project.id) throw { code: 'outside_workspace' }
      if (path === 'studio.png') throw { code: 'binary_file' }
      const text = content.get(path)
      if (text === undefined) throw { code: 'not_found' }
      return { path, content: text, bytes: new TextEncoder().encode(text).length }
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
    listTurns: async (sessionId, after) => {
      if (!sessions.some((s) => s.id === sessionId)) throw { code: 'not_found' }
      return demoTurns
        .filter((turn) => turn.sessionId === sessionId && turn.ordinal > after)
        .slice(0, 20)
        .map((turn) => ({ ...turn }))
    },
    setLocale: async (value) => {
      locale = value
    },
  }
}
