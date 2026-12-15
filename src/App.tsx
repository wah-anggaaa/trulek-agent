import {
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type PointerEvent,
  type KeyboardEvent,
} from 'react'
import {
  ArrowRight,
  ArrowUp,
  BookOpen,
  Check,
  ChevronRight,
  Monitor,
  GitCompareArrows,
  GitFork,
  AppWindow,
  Activity,
  Sparkles,
  FileCode2,
  FileText,
  Folder,
  FolderClosed,
  FolderOpen,
  FolderPlus,
  LockKeyhole,
  PanelLeftClose,
  PanelLeftOpen,
  PanelRightClose,
  PanelRightOpen,
  Plus,
  Send,
  Square,
  ChevronDown,
  RefreshCw,
  Search,
  ShieldCheck,
  History,
  X,
} from 'lucide-react'
import { SettingsContent, type SettingsSection } from './features/settings/SettingsContent'
import { notify } from './lib/notify'
import {
  ChangesPanel,
  PreviewPanel,
  ActivityPanel,
  AuditPanel,
  CheckpointPanel,
  MemoryPanel,
  WorktreePanel,
} from './features/workspace/ProjectPanels'
import { CommandApproval } from './features/workspace/CommandApproval'
import {
  readAttachments,
  attachmentPrompt,
  commentPrompt,
  projectFileAttachment,
  MAX_PROJECT_ATTACHMENT_BYTES,
  type TextAttachment,
} from './features/workspace/attachments'
import { lazy, Suspense } from 'react'
const TerminalWorkspace = lazy(() =>
  import('./features/workspace/TerminalWorkspace').then((m) => ({ default: m.TerminalWorkspace })),
)
import { useChatTurn } from './features/workspace/useChatTurn'
import { useSessions } from './features/workspace/useSessions'
import { SessionHistory, SessionList, TurnActivity } from './features/workspace/SessionViews'
import { chatGreetings, messages } from './i18n/messages'
import {
  errorCode,
  allowsAttempt,
  validInput,
  type DiffComment,
  type Entry,
  type ErrorCode,
  type Locale,
  type MemoryFile,
  type Project,
  type ProviderStatus,
  type TextFile,
  type WorkspaceBridge,
} from './lib/contracts'

type ContextTab =
  'files' | 'changes' | 'history' | 'memory' | 'worktree' | 'preview' | 'activity' | 'audit'
export function App({ bridge: sourceBridge }: { bridge: WorkspaceBridge }) {
  const bridge = sourceBridge
  const [workspaceTab, setWorkspaceTab] = useState<'chat' | 'terminal'>('chat')
  const [terminalVisited, setTerminalVisited] = useState(false)
  const [contextTab, setContextTab] = useState<ContextTab>('files')
  const [attachments, setAttachments] = useState<TextAttachment[]>([])
  const [projectContext, setProjectContext] = useState<
    (TextAttachment & { projectId: string }) | null
  >(null)
  const [attachmentError, setAttachmentError] = useState(false)
  const [attachmentBusy, setAttachmentBusy] = useState(false)
  const attachmentInput = useRef<HTMLInputElement>(null)
  const attachmentLock = useRef(false)
  const mainScroll = useRef<HTMLDivElement>(null)
  const [showScrollDown, setShowScrollDown] = useState(false)

  const [locale, setLocale] = useState<Locale>('id')
  const [projects, setProjects] = useState<Project[]>([])
  const [project, setProject] = useState<Project | null>(null)
  const [listing, setListing] = useState({
    entries: [] as Entry[],
    truncated: false,
    skippedEntries: 0,
  })
  const entries = listing.entries
  const [directory, setDirectory] = useState('')
  const [file, setFile] = useState<TextFile | null>(null)
  const [error, setError] = useState<ErrorCode | null>(null)
  const [busy, setBusy] = useState(true)
  const [filter, setFilter] = useState('')
  const [sidebar, setSidebar] = useState(false)
  const [filesPanel, setFilesPanel] = useState(false)
  const [panelAnimated, setPanelAnimated] = useState({ left: false, right: false })
  function markPanelAnimated(side: 'left' | 'right') {
    setPanelAnimated((old) => ({ ...old, [side]: true }))
  }
  const [draft, setDraft] = useState('')
  const [readProject, setReadProject] = useState<string | null>(null)
  const [reviewProject, setReviewProject] = useState<string | null>(null)
  const [planProject, setPlanProject] = useState<string | null>(null)
  const [projectMemory, setProjectMemory] = useState<MemoryFile | null>(null)
  const [commentStore, setCommentStore] = useState<{
    projectId: string
    items: DiffComment[]
  } | null>(null)
  const [projectlessSessions, setProjectlessSessions] = useState(false)
  const sessionProjectId = projectlessSessions ? null : (project?.id ?? null)
  const sessions = useSessions(bridge, sessionProjectId, locale)
  const [providerStatus, setProviderStatus] = useState<ProviderStatus | null>(null)
  const chat = useChatTurn(bridge, sessions.selected?.id ?? null)
  const acceptTurn = sessions.acceptTurn
  const pendingCompletions = chat.completions
  const drainCompletions = chat.drainCompletions
  useEffect(() => {
    if (!pendingCompletions.length) return
    const labels = messages[locale]
    for (const done of pendingCompletions) {
      acceptTurn(done)
      // OS notification opt-in: one per finished turn, foreground or not.
      notify(labels.notifyDone, done.assistantText.slice(0, 120) || done.userText.slice(0, 120))
    }
    drainCompletions()
  }, [pendingCompletions, acceptTurn, drainCompletions, locale])
  // Project memory loads automatically with the session: TRULEK.md/AGENTS.md is
  // read without any user input and rides along with every turn as context.
  const memoryProjectId = project?.id ?? null
  useEffect(() => {
    const load = bridge.memoryLoad
    let live = true
    void Promise.resolve().then(async () => {
      let loaded: MemoryFile | null = null
      if (memoryProjectId && load) {
        try {
          loaded = (await load(memoryProjectId)) ?? null
        } catch {
          loaded = null
        }
      }
      if (live) setProjectMemory(loaded)
    })
    return () => {
      live = false
    }
  }, [bridge, memoryProjectId])
  const contextFiles = projectContext ? [...attachments, projectContext] : attachments
  const fileChatDemo = bridge.environment === 'fixture' && bridge.fileChatDemo === true
  const canUseFileChat = bridge.environment === 'native' || fileChatDemo
  const canSend =
    canUseFileChat &&
    (fileChatDemo
      ? !!project && sessions.selected?.projectId === project.id
      : allowsAttempt(providerStatus)) &&
    !!sessions.selected &&
    (!projectContext || sessions.selected.projectId === projectContext.projectId) &&
    (!projectContext || bridge.environment !== 'native' || !!draft.trim()) &&
    validInput(attachmentPrompt(draft, contextFiles)) &&
    workspaceTab === 'chat' &&
    !attachmentBusy &&
    !chat.locked &&
    !file
  const diffComments =
    commentStore && commentStore.projectId === (project?.id ?? null) ? commentStore.items : []
  function addDiffComment(comment: DiffComment) {
    const projectId = project?.id ?? null
    if (!projectId) return
    setCommentStore((current) => ({
      projectId,
      items: [...((current && current.projectId === projectId && current.items) || []), comment],
    }))
  }
  function removeDiffComment(id: string) {
    setCommentStore((current) =>
      current && current.projectId === (project?.id ?? null)
        ? { ...current, items: current.items.filter((item) => item.id !== id) }
        : current,
    )
  }
  async function sendDraft() {
    if (!canSend || !sessions.selected || attachmentLock.current) return
    const text = draft,
      files = contextFiles
    const reviewed =
      projectContext && bridge.environment === 'native'
        ? {
            draft: commentPrompt(attachmentPrompt(text, attachments), diffComments),
            file: {
              projectId: projectContext.projectId,
              path: projectContext.name,
              content: projectContext.content,
            },
          }
        : undefined
    const requestRead =
      !reviewed &&
      !!project &&
      readProject === project.id &&
      sessions.selected.projectId === project.id
    const requestReview = requestRead && reviewProject === project?.id
    const requestPlan = requestRead && !requestReview && planProject === project?.id
    setReadProject(null)
    setReviewProject(null)
    setPlanProject(null)
    if (
      await chat.start(
        sessions.selected.id,
        commentPrompt(attachmentPrompt(text, files), diffComments),
        reviewed,
        requestRead,
        requestReview,
        requestPlan,
        projectMemory?.content,
      )
    ) {
      setDraft((current) => (current === text ? '' : current))
      setCommentStore(null)
      setProjectContext((current) =>
        current && files.some((sent) => sent.id === current.id) ? null : current,
      )
      setAttachments((current) => current.filter((f) => !files.some((sent) => sent.id === f.id)))
    }
  }
  function askAboutFile() {
    if (!project || !file || !canUseFileChat || busy || chat.locked || attachmentLock.current)
      return
    try {
      if (new TextEncoder().encode(file.content).byteLength > MAX_PROJECT_ATTACHMENT_BYTES) {
        setError('project_file_too_large')
        return
      }
      const context = projectFileAttachment(file, attachments)
      setProjectContext({ ...context, projectId: project.id })
      setAttachmentError(false)
      setProjectlessSessions(false)
      setDraft((current) => (current.trim() ? current : t.explainFilePrompt))
      setFile(null)
    } catch {
      setAttachmentError(true)
    }
  }
  const [sampleDialog, setSampleDialog] = useState(false)
  const [settingsOpen, setSettingsOpen] = useState(false)
  useEffect(() => {
    if (settingsOpen || bridge.environment !== 'native') return
    let active = true
    void bridge
      .providerStatus()
      .then((status) => {
        if (active) setProviderStatus(status)
      })
      .catch(() => {
        if (active) setProviderStatus(null)
      })
    return () => {
      active = false
    }
  }, [bridge, settingsOpen])
  const [settingsSection, setSettingsSection] = useState<SettingsSection>('general')
  const settingsDialog = useRef<HTMLDialogElement>(null)
  const settingsButton = useRef<HTMLButtonElement>(null)
  const [panelWidths, setPanelWidths] = useState({ left: 272, right: 300 })
  const [windowWidth, setWindowWidth] = useState(() => window.innerWidth)
  const [resizing, setResizing] = useState(false)
  const drag = useRef<{ side: 'left' | 'right'; x: number; width: number; pointer: number } | null>(
    null,
  )
  const leftToggle = useRef<HTMLButtonElement>(null)
  const rightToggle = useRef<HTMLButtonElement>(null)
  const room = Math.max(0, Math.max(560, windowWidth) - 380)
  const leftWidth = Math.min(panelWidths.left, Math.max(180, room - (filesPanel ? 180 : 0)))
  const rightWidth = Math.min(panelWidths.right, Math.max(180, room - (sidebar ? leftWidth : 0)))
  const maxLeft = Math.max(180, Math.min(440, room - (filesPanel ? rightWidth : 0)))
  const maxRight = Math.max(180, Math.min(440, room - (sidebar ? leftWidth : 0)))
  useEffect(() => {
    const resize = () => setWindowWidth(window.innerWidth)
    window.addEventListener('resize', resize)
    return () => window.removeEventListener('resize', resize)
  }, [])
  function resizePanel(side: 'left' | 'right', width: number) {
    const max = side === 'left' ? maxLeft : maxRight
    const next = Math.round(Math.max(180, Math.min(max, width)))
    // Freeze the opposite panel at its rendered width after a viewport clamp.
    // Otherwise it would consume freed space and prevent reversing the drag.
    setPanelWidths({
      left: side === 'left' ? next : leftWidth,
      right: side === 'right' ? next : rightWidth,
    })
  }
  function resizeStart(event: PointerEvent<HTMLDivElement>, side: 'left' | 'right') {
    if (event.button !== 0) return
    event.preventDefault()
    event.currentTarget.setPointerCapture(event.pointerId)
    drag.current = {
      side,
      x: event.clientX,
      width: side === 'left' ? leftWidth : rightWidth,
      pointer: event.pointerId,
    }
    setResizing(true)
  }
  function resizeMove(event: PointerEvent<HTMLDivElement>) {
    const current = drag.current
    if (!current || event.pointerId !== current.pointer) return
    resizePanel(
      current.side,
      current.width + (event.clientX - current.x) * (current.side === 'left' ? 1 : -1),
    )
  }
  function resizeEnd() {
    drag.current = null
    setResizing(false)
  }
  function resizeKey(event: KeyboardEvent<HTMLDivElement>, side: 'left' | 'right') {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return
    event.preventDefault()
    const width = side === 'left' ? leftWidth : rightWidth
    const direction = (event.key === 'ArrowRight' ? 1 : -1) * (side === 'left' ? 1 : -1)
    resizePanel(
      side,
      event.key === 'Home'
        ? 180
        : event.key === 'End'
          ? side === 'left'
            ? maxLeft
            : maxRight
          : width + direction * (event.shiftKey ? 40 : 10),
    )
  }
  function closePanel(side: 'left' | 'right') {
    markPanelAnimated(side)
    if (side === 'left') {
      setSidebar(false)
      leftToggle.current?.focus()
    } else {
      setFilesPanel(false)
      rightToggle.current?.focus()
    }
  }

  const dialog = useRef<HTMLDialogElement>(null)
  const sampleButton = useRef<HTMLButtonElement>(null)
  const sampleTrigger = useRef<HTMLElement | null>(null)
  const request = useRef(0)
  const t = messages[locale]
  // The idle "connection not verified" nag is gone on purpose; only real,
  // transient statuses remain visible below the composer.
  const otherRunning = Object.keys(chat.jobs).some(
    (id) => id !== sessions.selected?.id && chat.statusFor(id) === 'running',
  )
  // A job error is surfaced per session: the focused session shows its own in
  // the turn activity; any other session's failed job is surfaced in the
  // composer so it can be resumed without silently disappearing on switch.
  const surfacedJob =
    chat.job?.error &&
    chat.job.error !== 'file_changed' &&
    (file || chat.job.ticket.sessionId !== sessions.selected?.id)
      ? chat.job
      : (Object.values(chat.jobs).find(
          (entry) =>
            entry.error &&
            entry.error !== 'file_changed' &&
            entry.ticket.sessionId !== sessions.selected?.id,
        ) ?? null)
  const surfacedError = surfacedJob?.error ?? null
  const availabilityNote = fileChatDemo
    ? t.fileChatDemoStatus
    : chat.starting
      ? t.startingTurn
      : chat.active
        ? chat.stopRequested
          ? t.stopWaiting
          : t.streaming
        : otherRunning
          ? t.otherSessionTurn
          : allowsAttempt(providerStatus)
            ? ''
            : t.chatUnavailable
  const welcomeIndex =
    Array.from(sessions.selected?.id ?? '').reduce(
      (hash, character) => (Math.imul(hash, 31) + character.codePointAt(0)!) >>> 0,
      0,
    ) % chatGreetings[locale].length
  const showWelcome =
    !file &&
    !sessions.historyBusy &&
    !sessions.historyError &&
    sessions.turns.length === 0 &&
    !chat.starting &&
    !chat.job

  useEffect(() => {
    document.documentElement.lang = locale
  }, [locale])
  useEffect(() => {
    let alive = true
    async function load() {
      try {
        const snapshot = await bridge.snapshot()
        if (!alive) return
        setLocale(snapshot.locale)
        setProjects(snapshot.projects)
        if (snapshot.lastProjectId) {
          const active = await bridge.activateRecent(snapshot.lastProjectId)
          if (!alive) return
          // Activation has already changed the native capability. Keep the
          // selected project/session scope even if listing fails afterwards,
          // so the user can retry without picking the folder a second time.
          setProject(active)
          setDirectory('')
          setFile(null)
          setListing({ entries: [], truncated: false, skippedEntries: 0 })
          const rows = await bridge.listDirectory(active.id, '')
          if (alive) setListing(rows)
        }
      } catch (cause) {
        if (alive) setError(errorCode(cause))
      } finally {
        if (alive) setBusy(false)
      }
    }
    void load()
    return () => {
      alive = false
    }
  }, [bridge])
  useEffect(() => {
    if (sampleDialog) dialog.current?.showModal()
    else if (dialog.current?.open) dialog.current.close()
  }, [sampleDialog])

  useEffect(() => {
    if (settingsOpen) settingsDialog.current?.showModal()
    else if (settingsDialog.current?.open) settingsDialog.current.close()
  }, [settingsOpen])
  function closeSettings() {
    setSettingsOpen(false)
    settingsButton.current?.focus()
  }
  function changeLocale(value: Locale) {
    void operate(async () => {
      await bridge.setLocale(value)
      setLocale(value)
    })
  }

  async function operate(action: () => Promise<void>) {
    if (busy) return
    setBusy(true)
    setError(null)
    try {
      await action()
    } catch (cause) {
      setError(errorCode(cause))
    } finally {
      setBusy(false)
    }
  }
  async function activate(next: Project | null) {
    if (!next) return
    // The native activation has already changed its root capability. Keep the UI coherent even
    // if a directory changes between native validation and listing.
    request.current++
    setProjectContext(null)
    setReadProject(null)
    setReviewProject(null)
    setProject(next)
    setProjectlessSessions(false)
    markPanelAnimated('right')
    setFilesPanel(true)
    setFile(null)
    setDirectory('')
    setFilter('')
    setListing({ entries: [], truncated: false, skippedEntries: 0 })
    setProjects((old) => [next, ...old.filter((p) => p.id !== next.id)].slice(0, 20))
    setListing(await bridge.listDirectory(next.id, ''))
  }
  function openFolder() {
    if (bridge.environment === 'fixture') {
      sampleTrigger.current =
        document.activeElement instanceof HTMLElement ? document.activeElement : null
      setSampleDialog(true)
    } else void operate(async () => activate(await bridge.pickWorkspace()))
  }
  function closeSample() {
    setSampleDialog(false)
    if (sampleTrigger.current?.isConnected && !sampleTrigger.current.closest('[inert]'))
      sampleTrigger.current.focus()
    else sampleButton.current?.focus()
  }
  async function chooseEntry(entry: Entry) {
    if (!project) return
    const token = ++request.current
    await operate(async () => {
      if (entry.kind === 'directory') {
        const rows = await bridge.listDirectory(project.id, entry.path)
        if (token === request.current) {
          setListing(rows)
          setDirectory(entry.path)
          setFilter('')
        }
      } else {
        // Never leave the previous file visible underneath a new-file error.
        setFile(null)
        const next = await bridge.readText(project.id, entry.path)
        if (token === request.current) {
          setFile(next)
          setWorkspaceTab('chat')
        }
      }
    })
  }
  const visible = entries.filter((entry) =>
    entry.name.toLocaleLowerCase(locale).includes(filter.toLocaleLowerCase(locale)),
  )
  const unavailable = bridge.environment === 'unavailable'
  const isPreview = bridge.environment !== 'native'
  return (
    <div
      className={`app ${resizing ? 'is-resizing' : ''}`}
      data-panels-open={sidebar || filesPanel}
      style={
        {
          '--left-width': `${leftWidth}px`,
          '--right-width': `${rightWidth}px`,
          '--left-space': sidebar ? `${leftWidth + 28}px` : '52px',
          '--right-space': filesPanel ? `${rightWidth + 28}px` : '52px',
        } as CSSProperties
      }
    >
      <div className="panel-slot left-panel-slot">
        <aside
          id="project-panel"
          className="sidebar floating-panel"
          data-open={sidebar}
          data-animated={panelAnimated.left}
          inert={!sidebar}
          aria-hidden={!sidebar}
          aria-label={t.recent}
          onKeyDown={(event) => {
            if (event.key === 'Escape') {
              event.stopPropagation()
              closePanel('left')
            }
          }}
        >
          <div
            role="separator"
            aria-label={t.resizeNavigation}
            aria-orientation="vertical"
            aria-controls="project-panel"
            aria-valuemin={180}
            aria-valuemax={maxLeft}
            aria-valuenow={Math.round(leftWidth)}
            tabIndex={sidebar ? 0 : -1}
            className="panel-resizer left-resizer"
            onPointerDown={(event) => resizeStart(event, 'left')}
            onPointerMove={resizeMove}
            onPointerUp={resizeEnd}
            onPointerCancel={resizeEnd}
            onLostPointerCapture={resizeEnd}
            onKeyDown={(event) => resizeKey(event, 'left')}
            onDoubleClick={() => resizePanel('left', 272)}
          />
          <div className="sidebar-brand">
            <a className="brand" href="#main" aria-label="TRULEK">
              <span className="brand-mark" aria-hidden="true" />
              <span>TRULEK</span>
            </a>
          </div>
          <div className="sidebar-section-heading">
            <span>{t.recent}</span>
            <button
              className="icon-button"
              aria-label={t.openAnother}
              title={t.openAnother}
              onClick={openFolder}
              disabled={busy || unavailable}
            >
              <Plus size={16} />
            </button>
          </div>
          {projects.length ? (
            <div className="projects">
              {projects.map((recent) => (
                <button
                  key={recent.id}
                  className={`project-row ${project?.id === recent.id ? 'selected' : ''}`}
                  disabled={busy}
                  title={recent.path}
                  onClick={() =>
                    void operate(async () => activate(await bridge.activateRecent(recent.id)))
                  }
                >
                  <FolderClosed size={17} />
                  <span>
                    <strong>{recent.name}</strong>
                    <small title={recent.path}>{recent.path}</small>
                  </span>
                  {project?.id === recent.id && <span className="project-dot" />}
                </button>
              ))}
            </div>
          ) : (
            <div className="no-projects">
              <strong>{t.noRecent}</strong>
            </div>
          )}
          <SessionList
            key={sessionProjectId ?? 'projectless'}
            state={sessions}
            locale={locale}
            project={project}
            projectless={projectlessSessions}
            chat={chat}
            onScopeChange={(value) => {
              setProjectContext(null)
              setProjectlessSessions(value)
            }}
            unavailable={unavailable}
            onSelect={() => {
              setFile(null)
              setWorkspaceTab('chat')
            }}
          />
          <div className="sidebar-bottom panel-footer navigation-footer" />
        </aside>
      </div>
      <main id="main" className="main" tabIndex={-1}>
        <div className="workspace-header">
          {project && workspaceTab === 'chat' && (
            <span className="context-eyebrow" title={project.name}>
              {project.name}
            </span>
          )}
          <nav className="main-navigation" aria-label={t.mainNavigation}>
            <button
              className={`navigation-tab ${workspaceTab === 'chat' ? 'selected' : ''}`}
              aria-current={workspaceTab === 'chat' ? 'page' : undefined}
              onClick={() => {
                setFile(null)
                setWorkspaceTab('chat')
              }}
            >
              {t.chat}
            </button>
            <button
              className={`navigation-tab ${workspaceTab === 'terminal' ? 'selected' : ''}`}
              aria-current={workspaceTab === 'terminal' ? 'page' : undefined}
              onClick={() => {
                setTerminalVisited(true)
                setWorkspaceTab('terminal')
              }}
            >
              {t.terminal}
            </button>
            <button
              className={`navigation-tab ${settingsOpen ? 'selected' : ''}`}
              aria-haspopup="dialog"
              aria-expanded={settingsOpen}
              aria-controls="settings-dialog"
              onClick={(event) => {
                settingsButton.current = event.currentTarget
                setSettingsOpen(true)
              }}
            >
              {t.settings}
            </button>
          </nav>
        </div>

        {isPreview && (
          <div className="preview-notice" data-demo={fileChatDemo}>
            <span>{fileChatDemo ? t.fileChatDemoLabel : t.preview}</span>
            <p>
              {fileChatDemo ? t.fileChatDemoNote : unavailable ? t.unavailableNote : t.fixtureNote}
            </p>
          </div>
        )}
        {error && (
          <div className="error-banner" role="alert">
            <ShieldCheck size={17} />
            <span>{t[`error_${error}`]}</span>
            <button className="icon-button" aria-label={t.dismiss} onClick={() => setError(null)}>
              <X size={15} />
            </button>
          </div>
        )}
        {terminalVisited && (
          <Suspense fallback={<p role="status">{t.loading}</p>}>
            <TerminalWorkspace
              bridge={bridge}
              project={project}
              locale={locale}
              active={workspaceTab === 'terminal'}
            />
          </Suspense>
        )}
        <div
          className="main-scroll"
          tabIndex={0}
          aria-busy={busy}
          hidden={workspaceTab !== 'chat'}
          ref={mainScroll}
          onScroll={(event) => {
            const el = event.currentTarget
            const away = el.scrollHeight - el.scrollTop - el.clientHeight > 120
            setShowScrollDown((prev) => (prev === away ? prev : away))
          }}
        >
          {!file && (
            <>
              {showWelcome && (
                <div className="chat-welcome">
                  <div className="chat-welcome-mark" aria-hidden="true">
                    <img src="/trulek-mark.svg" alt="" width={64} height={64} />
                    <pre>
                      {Array.from({ length: 14 }, (_, row) =>
                        ['.:+*#@', '++::##', '*#.:+@'][row % 3].repeat(5),
                      ).join('\n')}
                    </pre>
                  </div>
                  <h1>{chatGreetings[locale][welcomeIndex]}</h1>
                </div>
              )}
              <SessionHistory
                bridge={bridge}
                state={sessions}
                locale={locale}
                omitTurnId={chat.job?.ticket.turnId}
              />
              <TurnActivity
                bridge={bridge}
                chat={chat}
                locale={locale}
                sessionId={sessions.selected?.id}
              />
            </>
          )}
          {project && file && (
            <section className="reader-area">
              <div className="project-heading">
                <div>
                  <span className="eyebrow">{t.reader}</span>
                  <h1>{project.name}</h1>
                  <p className="mono project-path" title={project.path}>
                    {project.path}
                  </p>
                </div>
                <div className="reader-actions">
                  <button className="secondary-button" disabled={busy} onClick={openFolder}>
                    <FolderPlus size={15} />
                    {t.openAnother}
                  </button>
                  {canUseFileChat && (
                    <button
                      className="primary-button"
                      disabled={busy || chat.locked || attachmentBusy}
                      onClick={askAboutFile}
                    >
                      <Sparkles size={15} />
                      {t.askAboutFile}
                    </button>
                  )}
                </div>
              </div>
              {file ? (
                <div className="file-view">
                  <div className="file-tab">
                    <FileCode2 size={16} />
                    <strong title={file.path}>{file.path}</strong>
                    <span>{t.utf8}</span>
                    <Check size={14} />
                  </div>
                  <div className="code-container" tabIndex={0} aria-label={file.path}>
                    <pre className="line-numbers" aria-hidden="true">
                      {file.content
                        .split('\n')
                        .map((_, index) => index + 1)
                        .join('\n')}
                    </pre>
                    <pre className="code-content">{file.content || ' '}</pre>
                  </div>
                  <div className="file-meta">
                    <span>
                      {file.content.split('\n').length} {t.lines}
                      <span className="meta-dot">·</span>
                      {file.bytes} {t.bytes}
                    </span>
                  </div>
                </div>
              ) : (
                <div className="reader-empty">
                  <div className="reader-empty-icon">
                    <FileText size={31} strokeWidth={1.2} />
                  </div>
                  <h2>{t.selectFile}</h2>
                  <p>{t.selectFileText}</p>
                </div>
              )}
            </section>
          )}
        </div>
        <section className="composer-dock" aria-label={t.composer} hidden={workspaceTab !== 'chat'}>
          {showScrollDown && (
            <button
              type="button"
              className="scroll-down"
              aria-label={t.scrollToBottom}
              onClick={() => {
                const el = mainScroll.current
                if (!el) return
                const reduce = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
                el.scrollTo({ top: el.scrollHeight, behavior: reduce ? 'auto' : 'smooth' })
              }}
            >
              <ChevronDown size={17} />
            </button>
          )}
          <div className="composer-box" aria-busy={attachmentBusy}>
            <div
              className="composer-progress"
              data-on={chat.starting || chat.active ? '' : undefined}
              aria-hidden="true"
            >
              <i />
            </div>
            <div className="composer-context">
              <span className="device-context">
                <Monitor size={13} />
                {t.thisComputer}
              </span>
              <button
                ref={sampleButton}
                className="project-picker"
                aria-label={project ? t.chooseProject : t.open}
                title={project?.path ?? t.open}
                onClick={openFolder}
                disabled={busy || unavailable}
              >
                <span>{project?.name ?? t.noProject}</span>
                <ChevronDown size={11} />
              </button>
            </div>
            {/* The stale-file verdict is silenced here on purpose: a reviewed-file
                send self-heals with a refreshed copy (see useChatTurn), and the
                backend still blocks any send it cannot verify. */}
            {chat.error && chat.error !== 'file_changed' && (
              <div className="composer-error">
                <p role="alert">{t[`error_${chat.error}`]}</p>
                {chat.recovering && (
                  <button className="text-action" onClick={chat.rediscover}>
                    {t.resumeTurn}
                  </button>
                )}
              </div>
            )}
            {chat.stopError && chat.stopError !== 'file_changed' && (
              <p role="alert" className="composer-error">
                {t[`error_${chat.stopError}`]}
              </p>
            )}
            {surfacedJob && surfacedError && (
              <div className="composer-error">
                <p role="alert">{t[`error_${surfacedError}`]}</p>
                <button
                  className="text-action"
                  onClick={() => chat.retry(surfacedJob.ticket.sessionId)}
                >
                  {surfacedJob.outcome ? t.retryAck : t.resumeTurn}
                </button>
              </div>
            )}
            <input
              ref={attachmentInput}
              type="file"
              multiple
              hidden
              aria-label={t.attachedFiles}
              accept="text/*,.md,.json,.ts,.tsx,.js,.jsx,.rs,.toml,.yaml,.yml,.html,.css,.csv,.log,.py,.sh"
              onChange={async (event) => {
                const files = Array.from(event.target.files ?? [])
                event.target.value = ''
                if (fileChatDemo || attachmentLock.current) return
                attachmentLock.current = true
                setAttachmentBusy(true)
                setAttachmentError(false)
                try {
                  const next = await readAttachments(files, contextFiles)
                  setAttachments([...attachments, ...next.slice(contextFiles.length)])
                } catch {
                  setAttachmentError(true)
                } finally {
                  attachmentLock.current = false
                  setAttachmentBusy(false)
                }
              }}
            />
            {projectContext && sessions.selected?.projectId !== projectContext.projectId && (
              <p className="composer-privacy" role="status">
                {t.fileContextSessionHint}
              </p>
            )}
            <div className="composer-input-surface">
              <textarea
                aria-label={t.messageDraft}
                placeholder={t.messagePlaceholder}
                value={draft}
                onChange={(event) => setDraft(event.target.value)}
                aria-describedby="chat-availability"
                title={t.localDraft}
                spellCheck={false}
              />
              {bridge.environment === 'native' &&
                bridge.decideProjectRead &&
                project &&
                sessions.selected?.projectId === project.id &&
                !projectContext && (
                  <>
                    <label className="project-read-opt-in">
                      <input
                        type="checkbox"
                        checked={readProject === project.id}
                        disabled={chat.locked || busy}
                        onChange={(event) => {
                          setReadProject(event.target.checked ? project.id : null)
                          if (!event.target.checked) {
                            setReviewProject(null)
                            setPlanProject(null)
                          }
                        }}
                      />
                      <span className="sr-only">{t.projectReadOptIn}</span>
                    </label>
                    {readProject === project.id && (
                      <>
                        <label className="project-read-opt-in">
                          <input
                            type="checkbox"
                            checked={reviewProject === project.id}
                            disabled={chat.locked || busy}
                            onChange={(event) => {
                              setReviewProject(event.target.checked ? project.id : null)
                              if (event.target.checked) setPlanProject(null)
                            }}
                          />
                          <span className="sr-only">{t.projectReviewOptIn}</span>
                        </label>
                        <label className="project-read-opt-in">
                          <input
                            type="checkbox"
                            checked={planProject === project.id}
                            disabled={chat.locked || busy}
                            onChange={(event) => {
                              setPlanProject(event.target.checked ? project.id : null)
                              if (event.target.checked) setReviewProject(null)
                            }}
                          />
                          <span className="sr-only">{t.projectPlanOptIn}</span>
                        </label>
                      </>
                    )}
                  </>
                )}
              {contextFiles.length > 0 && (
                <ul className="attachment-list" aria-label={t.attachedFiles}>
                  {contextFiles.map((f) => (
                    <li key={f.id}>
                      <span title={f.name}>{f.name}</span>
                      <button
                        className="icon-button"
                        disabled={chat.locked || attachmentBusy}
                        aria-label={`${t.removeAttachment} ${f.name}`}
                        onClick={() => {
                          if (f.id === projectContext?.id) setProjectContext(null)
                          else setAttachments((old) => old.filter((a) => a.id !== f.id))
                        }}
                      >
                        <X size={13} />
                      </button>
                    </li>
                  ))}
                </ul>
              )}
              {attachmentError && (
                <p className="composer-error" role="alert">
                  {t.attachmentError}
                </p>
              )}
              <div className="composer-controls">
                <div className="composer-options">
                  <button
                    className="icon-button"
                    disabled={
                      fileChatDemo || chat.locked || attachmentBusy || contextFiles.length >= 4
                    }
                    aria-label={t.attach}
                    title={t.attach}
                    onClick={() => attachmentInput.current?.click()}
                  >
                    <Plus size={16} />
                  </button>
                  <button
                    className="composer-option model-option"
                    aria-haspopup="dialog"
                    aria-label={t.providerSettings}
                    onClick={(event) => {
                      settingsButton.current = event.currentTarget
                      setSettingsSection('provider')
                      setSettingsOpen(true)
                    }}
                    title={t.providerSettings}
                  >
                    <Sparkles size={13} />
                    <span>{providerStatus?.config?.model ?? t.model}</span>
                    <ChevronDown size={11} />
                  </button>
                </div>
                <div className="composer-submit">
                  <span className="composer-readonly" title={t.noMutation}>
                    <ShieldCheck size={12} />
                    {t.readOnly}
                  </span>
                  {chat.active ? (
                    <button
                      className="icon-button send-button stop-button"
                      aria-label={t.stopTurn}
                      title={t.stopTurn}
                      disabled={chat.stopping}
                      onClick={() => void chat.stop()}
                    >
                      <Square size={14} />
                    </button>
                  ) : (
                    <button
                      className="icon-button send-button"
                      disabled={!canSend}
                      aria-label={t.send}
                      title={canSend ? t.send : t.chatUnavailable}
                      onClick={() => void sendDraft()}
                    >
                      <Send size={16} />
                    </button>
                  )}
                </div>
              </div>
            </div>
          </div>
          {availabilityNote ? (
            <div className="composer-footnote" id="chat-availability">
              <span className="status-dot" />
              {availabilityNote}
            </div>
          ) : null}
        </section>
      </main>
      <div className="panel-slot right-panel-slot">
        <aside
          id="context-panel"
          className="files-panel floating-panel"
          data-open={filesPanel}
          data-animated={panelAnimated.right}
          inert={!filesPanel}
          aria-hidden={!filesPanel}
          aria-label={t.contextPanel}
          onKeyDown={(event) => {
            if (event.key === 'Escape') {
              event.stopPropagation()
              closePanel('right')
            }
          }}
        >
          <div
            role="separator"
            aria-label={t.resizeContext}
            aria-orientation="vertical"
            aria-controls="context-panel"
            aria-valuemin={180}
            aria-valuemax={maxRight}
            aria-valuenow={Math.round(rightWidth)}
            tabIndex={filesPanel ? 0 : -1}
            className="panel-resizer right-resizer"
            onPointerDown={(event) => resizeStart(event, 'right')}
            onPointerMove={resizeMove}
            onPointerUp={resizeEnd}
            onPointerCancel={resizeEnd}
            onLostPointerCapture={resizeEnd}
            onKeyDown={(event) => resizeKey(event, 'right')}
            onDoubleClick={() => resizePanel('right', 300)}
          />
          <div className="context-tabs" role="tablist" aria-label={t.contextPanel}>
            {(
              [
                { id: 'files', label: t.files, icon: FileText },
                { id: 'changes', label: t.changes, icon: GitCompareArrows },
                { id: 'history', label: t.historyTitle, icon: History },
                { id: 'memory', label: t.memoryTitle, icon: BookOpen },
                { id: 'worktree', label: t.worktreeTitle, icon: GitFork },
                { id: 'preview', label: t.projectPreview, icon: AppWindow },
                { id: 'activity', label: t.activity, icon: Activity },
                { id: 'audit', label: t.auditTitle, icon: ShieldCheck },
              ] as const
            ).map((tab) => (
              <button
                key={tab.id}
                id={`${tab.id}-tab`}
                role="tab"
                aria-selected={contextTab === tab.id}
                aria-controls={`${tab.id}-content`}
                title={tab.label}
                onClick={() => setContextTab(tab.id)}
              >
                <tab.icon size={14} />
                <span>{tab.label}</span>
              </button>
            ))}
          </div>
          <div
            id="files-content"
            role="tabpanel"
            aria-labelledby="files-tab"
            className="files-content"
            hidden={contextTab !== 'files'}
          >
            <div className="files-header">
              <div>
                <FileText size={15} />
                <span>{t.files}</span>
                {project && <small>{entries.length}</small>}
              </div>
            </div>
            {project ? (
              <>
                <div className="directory-controls">
                  <button
                    className="icon-button"
                    aria-label={t.up}
                    disabled={busy || !directory}
                    onClick={() =>
                      void operate(async () => {
                        const parent = directory.split('/').slice(0, -1).join('/')
                        setListing(await bridge.listDirectory(project.id, parent))
                        setDirectory(parent)
                        setFilter('')
                      })
                    }
                  >
                    <ArrowUp size={14} />
                  </button>
                  <span className="mono" title={directory || t.root}>
                    {directory || project.name}
                  </span>
                  <button
                    className="icon-button"
                    aria-label={t.refresh}
                    disabled={busy}
                    onClick={() =>
                      void operate(async () =>
                        setListing(await bridge.listDirectory(project.id, directory)),
                      )
                    }
                  >
                    <RefreshCw size={13} />
                  </button>
                </div>
                <label className="search-field">
                  <Search size={14} />
                  <input
                    aria-label={t.search}
                    placeholder={t.searchPlaceholder}
                    value={filter}
                    onChange={(event) => setFilter(event.target.value)}
                  />
                </label>
                {listing.truncated && <p role="status">{t.directoryTruncated}</p>}
                {listing.skippedEntries > 0 && (
                  <p role="status">
                    {t.directorySkipped} ({listing.skippedEntries})
                  </p>
                )}
                <div className="file-list">
                  {visible.map((entry) => (
                    <button
                      key={entry.path}
                      title={entry.kind === 'blocked' ? t.blocked : entry.name}
                      className={`file-row ${entry.path === file?.path ? 'active' : ''}`}
                      aria-label={entry.name}
                      disabled={busy || entry.kind === 'blocked'}
                      onClick={() => void chooseEntry(entry)}
                    >
                      {entry.kind === 'directory' ? (
                        <Folder size={16} />
                      ) : entry.kind === 'blocked' ? (
                        <LockKeyhole size={14} />
                      ) : (
                        <FileCode2 size={15} />
                      )}
                      <span>{entry.name}</span>
                      {entry.kind === 'directory' && <ChevronRight size={12} />}
                    </button>
                  ))}
                  {!visible.length && (
                    <p className="list-empty">{filter ? t.noMatches : t.emptyDir}</p>
                  )}
                </div>
              </>
            ) : (
              <div className="files-empty">
                <div className="folder-illustration">
                  <FolderOpen size={35} strokeWidth={1.1} />
                  <span />
                  <span />
                  <span />
                </div>
                <span className="eyebrow">{t.explorer}</span>
                <h2>{t.nothingOpen}</h2>
                <p>{t.explorerHint}</p>
                <span className="empty-line" />
              </div>
            )}
            <div className="panel-footer" />
          </div>
          <div
            id="changes-content"
            role="tabpanel"
            aria-labelledby="changes-tab"
            hidden={contextTab !== 'changes'}
          >
            <ChangesPanel
              bridge={bridge}
              project={project}
              locale={locale}
              active={filesPanel && contextTab === 'changes'}
              comments={diffComments}
              onAddComment={addDiffComment}
              onRemoveComment={removeDiffComment}
            />
          </div>
          <div
            id="history-content"
            role="tabpanel"
            aria-labelledby="history-tab"
            hidden={contextTab !== 'history'}
          >
            <CheckpointPanel
              bridge={bridge}
              project={project}
              locale={locale}
              active={filesPanel && contextTab === 'history'}
            />
          </div>
          <div
            id="memory-content"
            role="tabpanel"
            aria-labelledby="memory-tab"
            hidden={contextTab !== 'memory'}
          >
            <MemoryPanel
              bridge={bridge}
              project={project}
              locale={locale}
              active={filesPanel && contextTab === 'memory'}
              memory={projectMemory}
              onSaved={setProjectMemory}
            />
          </div>
          <div
            id="worktree-content"
            role="tabpanel"
            aria-labelledby="worktree-tab"
            hidden={contextTab !== 'worktree'}
          >
            <WorktreePanel
              bridge={bridge}
              project={project}
              locale={locale}
              active={filesPanel && contextTab === 'worktree'}
              onOpenProject={(next) => void operate(async () => activate(next))}
            />
          </div>
          <div
            id="preview-content"
            role="tabpanel"
            aria-labelledby="preview-tab"
            hidden={contextTab !== 'preview'}
          >
            <PreviewPanel
              bridge={bridge}
              project={project}
              file={file}
              locale={locale}
              active={filesPanel && contextTab === 'preview'}
            />
          </div>
          <div
            id="activity-content"
            role="tabpanel"
            aria-labelledby="activity-tab"
            hidden={contextTab !== 'activity'}
          >
            <ActivityPanel
              bridge={bridge}
              locale={locale}
              active={filesPanel && contextTab === 'activity'}
            />
          </div>
          <div
            id="audit-content"
            role="tabpanel"
            aria-labelledby="audit-tab"
            hidden={contextTab !== 'audit'}
          >
            <AuditPanel
              bridge={bridge}
              locale={locale}
              active={filesPanel && contextTab === 'audit'}
            />
          </div>
        </aside>
      </div>
      {/* Stable controls sit flush in the footer's outer corner when open.
          Keeping the same nodes preserves focus and the icon animation anchors. */}
      <button
        ref={leftToggle}
        className={`corner-toggle left-toggle ${sidebar ? 'active' : ''}`}
        aria-label={sidebar ? t.hideSidebar : t.showSidebar}
        aria-expanded={sidebar}
        aria-controls="project-panel"
        onClick={() => {
          markPanelAnimated('left')
          setSidebar(!sidebar)
        }}
        title={sidebar ? t.hideSidebar : t.showSidebar}
      >
        {sidebar ? <PanelLeftClose size={18} /> : <PanelLeftOpen size={18} />}
        {!(sidebar || filesPanel) && <span>{t.projectsLabel}</span>}
      </button>
      <button
        ref={rightToggle}
        className={`corner-toggle right-toggle ${filesPanel ? 'active' : ''}`}
        aria-label={filesPanel ? t.closeContext : t.showFiles}
        aria-expanded={filesPanel}
        aria-controls="context-panel"
        onClick={() => {
          markPanelAnimated('right')
          setFilesPanel(!filesPanel)
        }}
        title={filesPanel ? t.closeContext : t.showFiles}
      >
        {!(sidebar || filesPanel) && <span>{t.contextLabel}</span>}
        {filesPanel ? <PanelRightClose size={18} /> : <PanelRightOpen size={18} />}
      </button>
      <dialog
        ref={settingsDialog}
        id="settings-dialog"
        className="settings-dialog"
        aria-labelledby="settings-title"
        onKeyDown={(event) => {
          if (event.key !== 'Tab') return
          const controls = Array.from(
            event.currentTarget.querySelectorAll<HTMLElement>(
              'button:not(:disabled), select:not(:disabled), input:not(:disabled), textarea:not(:disabled), a[href]',
            ),
          )
          const first = controls[0]
          const last = controls.at(-1)
          if (event.shiftKey && document.activeElement === first) {
            event.preventDefault()
            last?.focus()
          } else if (!event.shiftKey && document.activeElement === last) {
            event.preventDefault()
            first?.focus()
          }
        }}
        onCancel={(event) => {
          event.preventDefault()
          closeSettings()
        }}
        onClose={closeSettings}
        onClick={(event) => {
          if (event.target !== event.currentTarget) return
          const rect = event.currentTarget.getBoundingClientRect()
          if (
            event.clientX < rect.left ||
            event.clientX > rect.right ||
            event.clientY < rect.top ||
            event.clientY > rect.bottom
          )
            closeSettings()
        }}
      >
        <div className="settings-heading">
          <div>
            <span className="eyebrow">TRULEK</span>
            <h2 id="settings-title">{t.settings}</h2>
          </div>
          <button
            className="icon-button"
            aria-label={t.closeSettings}
            onClick={closeSettings}
            autoFocus
          >
            <X size={18} />
          </button>
        </div>
        <SettingsContent
          bridge={bridge}
          open={settingsOpen}
          section={settingsSection}
          onSection={setSettingsSection}
          locale={locale}
          localeBusy={busy}
          onLocale={changeLocale}
          onStatus={setProviderStatus}
          projectId={project?.id ?? null}
        />
        {error && (
          <p className="settings-error" role="alert">
            {t[`error_${error}`]}
          </p>
        )}
      </dialog>
      <CommandApproval bridge={bridge} locale={locale} projectId={project?.id ?? null} />
      <dialog
        ref={dialog}
        className="sample-dialog"
        onCancel={() => setSampleDialog(false)}
        onClose={() => setSampleDialog(false)}
        aria-labelledby="sample-title"
      >
        <FolderOpen size={28} className="dialog-icon" />
        <h2 id="sample-title">{t.pickSample}</h2>
        <p>{t.sampleDescription}</p>
        <div className="dialog-actions">
          <button className="secondary-button" onClick={closeSample}>
            {t.cancel}
          </button>
          <button
            className="primary-button"
            onClick={() => {
              closeSample()
              void operate(async () => activate(await bridge.pickWorkspace()))
            }}
          >
            <Folder size={16} />
            {t.sampleProject}
            <ArrowRight size={15} />
          </button>
        </div>
      </dialog>
    </div>
  )
}
