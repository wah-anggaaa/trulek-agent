import { useEffect, useRef, useState } from 'react'
import {
  ArrowRight,
  ArrowUp,
  Check,
  ChevronRight,
  Circle,
  FileCode2,
  FileText,
  Folder,
  FolderClosed,
  FolderOpen,
  FolderPlus,
  Globe2,
  LockKeyhole,
  PanelLeftClose,
  PanelLeftOpen,
  PanelRightClose,
  PanelRightOpen,
  Plus,
  Send,
  ChevronDown,
  Paperclip,
  Settings2,
  RefreshCw,
  Search,
  ShieldCheck,
  X,
} from 'lucide-react'
import { messages } from './i18n/messages'
import {
  errorCode,
  type Entry,
  type ErrorCode,
  type Locale,
  type Project,
  type TextFile,
  type WorkspaceBridge,
} from './lib/contracts'

export function App({ bridge }: { bridge: WorkspaceBridge }) {
  const [locale, setLocale] = useState<Locale>('id')
  const [projects, setProjects] = useState<Project[]>([])
  const [project, setProject] = useState<Project | null>(null)
  const [entries, setEntries] = useState<Entry[]>([])
  const [directory, setDirectory] = useState('')
  const [file, setFile] = useState<TextFile | null>(null)
  const [error, setError] = useState<ErrorCode | null>(null)
  const [busy, setBusy] = useState(true)
  const [filter, setFilter] = useState('')
  const [sidebar, setSidebar] = useState(true)
  const [filesPanel, setFilesPanel] = useState(false)
  const [draft, setDraft] = useState('')
  const [sampleDialog, setSampleDialog] = useState(false)
  const dialog = useRef<HTMLDialogElement>(null)
  const sampleButton = useRef<HTMLButtonElement>(null)
  const request = useRef(0)
  const t = messages[locale]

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
          const rows = await bridge.listDirectory(active.id, '')
          if (alive) {
            setProject(active)
            setFilesPanel(true)
            setEntries(rows)
          }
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
    setProject(next)
    setFilesPanel(true)
    setFile(null)
    setDirectory('')
    setFilter('')
    setEntries([])
    setProjects((old) => [next, ...old.filter((p) => p.id !== next.id)].slice(0, 20))
    setEntries(await bridge.listDirectory(next.id, ''))
  }
  function openFolder() {
    if (bridge.environment === 'fixture') setSampleDialog(true)
    else void operate(async () => activate(await bridge.pickWorkspace()))
  }
  function closeSample() {
    setSampleDialog(false)
    sampleButton.current?.focus()
  }
  async function chooseEntry(entry: Entry) {
    if (!project) return
    const token = ++request.current
    await operate(async () => {
      if (entry.kind === 'directory') {
        const rows = await bridge.listDirectory(project.id, entry.path)
        if (token === request.current) {
          setEntries(rows)
          setDirectory(entry.path)
          setFilter('')
        }
      } else {
        // Never leave the previous file visible underneath a new-file error.
        setFile(null)
        const next = await bridge.readText(project.id, entry.path)
        if (token === request.current) setFile(next)
      }
    })
  }
  const visible = entries.filter((entry) =>
    entry.name.toLocaleLowerCase(locale).includes(filter.toLocaleLowerCase(locale)),
  )
  const unavailable = bridge.environment === 'unavailable'
  const isPreview = bridge.environment !== 'native'
  return (
    <div className={`app ${sidebar ? '' : 'nav-collapsed'} ${filesPanel ? '' : 'files-collapsed'}`}>
      <header className="topbar">
        <a className="brand" href="#main" aria-label="TRULEK">
          <BirdMark />
          <span>TRULEK</span>
          <span className="brand-period">.</span>
        </a>
        <span className="header-divider" />
        <span className="product-label">WORKSPACE</span>
        <nav className="main-navigation" aria-label={t.mainNavigation}>
          <button className="navigation-tab selected" aria-current="page">
            {t.chat}
          </button>
          <button className="navigation-tab" disabled title={t.notAvailable}>
            {t.terminal}
          </button>
          <button className="navigation-tab" disabled title={t.notAvailable}>
            {t.settings}
          </button>
        </nav>
        <div className="topbar-right">
          <label className="language-picker">
            <Globe2 size={14} />
            <select
              aria-label={t.language}
              value={locale}
              disabled={busy}
              onChange={(event) => {
                const value = event.target.value as Locale
                void operate(async () => {
                  await bridge.setLocale(value)
                  setLocale(value)
                })
              }}
            >
              <option value="id">ID</option>
              <option value="en">EN</option>
            </select>
          </label>
        </div>
      </header>
      <aside className="sidebar" aria-label={t.recent}>
        <div className="sidebar-section-heading">
          <span>{t.recent}</span>
          <button
            className="icon-button"
            ref={sampleButton}
            aria-label={t.open}
            title={t.open}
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
        <div className="sidebar-bottom">
          <button
            className="sidebar-folder-action"
            onClick={openFolder}
            disabled={busy || unavailable}
          >
            <FolderPlus size={14} />
            {t.openShort}
          </button>
        </div>
      </aside>
      <main id="main" className="main" tabIndex={-1}>
        <div className="workspace-toolbar">
          <div className="toolbar-breadcrumb">
            <button
              className="icon-button"
              aria-label={sidebar ? t.hideSidebar : t.showSidebar}
              title={sidebar ? t.hideSidebar : t.showSidebar}
              onClick={() => setSidebar(!sidebar)}
            >
              {sidebar ? <PanelLeftClose size={17} /> : <PanelLeftOpen size={17} />}
            </button>
            <span className="toolbar-line" />
            <div className="session-context">
              <span className="context-eyebrow">{project?.name ?? t.workspace}</span>
              <h1>{t.chat}</h1>
            </div>
          </div>
          <div className="toolbar-actions">
            <span className="read-only">
              <LockKeyhole size={11} />
              {t.readOnly}
            </span>
            {!filesPanel && (
              <button
                className="icon-button"
                aria-label={t.showFiles}
                onClick={() => setFilesPanel(true)}
              >
                <PanelRightOpen size={17} />
              </button>
            )}
          </div>
        </div>
        {isPreview && (
          <div className="preview-notice">
            <span>{t.preview}</span>
            <p>{unavailable ? t.unavailableNote : t.fixtureNote}</p>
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
        <div className="main-scroll" aria-busy={busy}>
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
                <button className="secondary-button" disabled={busy} onClick={openFolder}>
                  <FolderPlus size={15} />
                  {t.openAnother}
                </button>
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
                    <span>
                      <LockKeyhole size={11} />
                      {t.readOnly}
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
                  <span className="mono">{t.limit}</span>
                </div>
              )}
            </section>
          )}
        </div>
        <section className="composer-dock" aria-label={t.composer}>
          <div className="composer-box">
            <textarea
              aria-label={t.messageDraft}
              placeholder={t.messagePlaceholder}
              value={draft}
              onChange={(event) => setDraft(event.target.value)}
              aria-describedby="chat-availability"
              spellCheck={false}
            />
            <div className="composer-controls">
              <div className="composer-options">
                <button
                  className="icon-button"
                  disabled
                  aria-label={t.attach}
                  title={t.notAvailable}
                >
                  <Paperclip size={15} />
                </button>
                <span className="composer-project" title={project?.path}>
                  <FolderOpen size={15} />
                  {project?.name ?? t.noProject}
                </span>
                <span className="composer-divider" />
                <button className="composer-option" disabled>
                  <Settings2 size={13} />
                  {t.model}
                  <ChevronDown size={12} />
                </button>
                <span className="composer-divider" />
                <button className="composer-option" disabled>
                  {t.agent}
                  <ChevronDown size={12} />
                </button>
                <span className="composer-divider" />
                <span className="composer-readonly">
                  <LockKeyhole size={12} />
                  {t.readOnly}
                </span>
              </div>
              <div className="composer-submit">
                <span id="chat-availability">{t.chatUnavailable}</span>
                <button
                  className="icon-button send-button"
                  disabled
                  aria-label={t.send}
                  title={t.chatUnavailable}
                >
                  <Send size={17} />
                </button>
              </div>
            </div>
          </div>
        </section>
      </main>
      {filesPanel && (
        <aside className="files-panel" aria-label={t.files}>
          <div className="files-header">
            <div>
              <FileText size={15} />
              <span>{t.files}</span>
              {project && <small>{entries.length}</small>}
            </div>
            <button
              className="icon-button"
              aria-label={t.hideFiles}
              onClick={() => setFilesPanel(false)}
            >
              <PanelRightClose size={17} />
            </button>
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
                      setEntries(await bridge.listDirectory(project.id, parent))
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
                      setEntries(await bridge.listDirectory(project.id, directory)),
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
              <div className="explorer-bottom">
                <LockKeyhole size={13} />
                <span>{t.limit}</span>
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
          <div className="panel-footer">
            <Circle size={7} fill="currentColor" />
            <span className="mono">{t.readOnly}</span>
          </div>
        </aside>
      )}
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
function BirdMark() {
  return (
    <svg viewBox="0 0 44 44" fill="none" aria-hidden="true">
      <path
        d="M7 31c7-1 10-4 13-11l4-10 4 6 9 2-8 4c-1 8-6 13-16 12"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="m17 27 9-7-3 11M21 34l-2 6m8-9-1 8M25 10l1-5"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
      />
      <circle cx="28" cy="16" r="1" fill="currentColor" />
    </svg>
  )
}
