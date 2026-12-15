import { useEffect, useRef, useState } from 'react'
import { messages } from '../../i18n/messages'
import {
  errorCode,
  type ActivityEntry,
  type AuditEntry,
  type CheckpointSnapshot,
  type DiffComment,
  type ErrorCode,
  type Locale,
  type MemoryFile,
  type Project,
  type ProjectChanges,
  type TextFile,
  type WorktreeInfo,
  type WorkspaceBridge,
} from '../../lib/contracts'
import { parseDiffLines, type DiffLine } from './diffLines'
type ChangesPanelProps = {
  bridge: WorkspaceBridge
  project: Project | null
  locale: Locale
  active: boolean
  comments?: DiffComment[]
  onAddComment?: (comment: DiffComment) => void
  onRemoveComment?: (id: string) => void
}
export function ChangesPanel(props: ChangesPanelProps) {
  // Retire cached output AND pending requests at every project boundary,
  // including transitions while the panel is hidden or has no project.
  return <ProjectChangesPanel key={props.project?.id ?? 'no-project'} {...props} />
}
export function GitActions({
  bridge,
  project,
  locale,
}: Pick<ChangesPanelProps, 'bridge' | 'project' | 'locale'>) {
  const t = messages[locale]
  const [branchName, setBranchName] = useState('')
  const [message, setMessage] = useState('')
  const [prTitle, setPrTitle] = useState('')
  const [prBase, setPrBase] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<ErrorCode | null>(null)
  const [result, setResult] = useState<string | null>(null)
  const generation = useRef(0)
  async function run(action: () => Promise<string | void>, done: string) {
    if (busy || !project) return
    const token = ++generation.current
    setBusy(true)
    setError(null)
    setResult(null)
    try {
      const value = await action()
      if (token === generation.current) {
        setResult(typeof value === 'string' && value ? `${done} ${value}` : done)
      }
    } catch (cause) {
      if (token === generation.current) setError(errorCode(cause))
    } finally {
      if (token === generation.current) setBusy(false)
    }
  }
  return (
    <section className="git-actions" aria-label={t.gitTitle}>
      <p>{t.gitHint}</p>
      <div className="git-row">
        <input
          aria-label={t.gitBranchName}
          value={branchName}
          disabled={busy}
          onChange={(event) => setBranchName(event.target.value)}
        />
        <button
          className="text-action"
          disabled={busy || !project || !bridge.gitBranch || !branchName.trim()}
          onClick={() => {
            const call = bridge.gitBranch
            const target = project
            if (!call || !target) return
            void run(() => call(target.id, branchName.trim()), t.gitBranchDone)
          }}
        >
          {t.gitBranch}
        </button>
      </div>
      <div className="git-row">
        <textarea
          aria-label={t.gitCommitMessage}
          value={message}
          disabled={busy}
          onChange={(event) => setMessage(event.target.value)}
        />
        <button
          className="text-action"
          disabled={busy || !project || !bridge.gitCommit || !message.trim()}
          onClick={() => {
            const call = bridge.gitCommit
            const target = project
            if (!call || !target) return
            void run(() => call(target.id, message), t.gitCommitDone)
          }}
        >
          {t.gitCommit}
        </button>
      </div>
      <button
        className="text-action"
        disabled={busy || !project || !bridge.gitPush}
        onClick={() => {
          const call = bridge.gitPush
          const target = project
          if (!call || !target) return
          void run(() => call(target.id), t.gitPushDone)
        }}
      >
        {t.gitPush}
      </button>
      <div className="git-row">
        <input
          aria-label={t.gitPrTitle}
          value={prTitle}
          disabled={busy}
          onChange={(event) => setPrTitle(event.target.value)}
        />
        <input
          aria-label={t.gitPrBase}
          value={prBase}
          disabled={busy}
          onChange={(event) => setPrBase(event.target.value)}
        />
        <button
          className="text-action"
          disabled={busy || !project || !bridge.prCreate || !prTitle.trim()}
          onClick={() => {
            const call = bridge.prCreate
            const target = project
            if (!call || !target) return
            void run(() => call(target.id, prTitle.trim(), '', prBase), t.gitPrDone)
          }}
        >
          {t.gitPr}
        </button>
      </div>
      {busy && <p role="status">{t.loading}</p>}
      {error && <p role="alert">{t[`error_${error}`]}</p>}
      {result && <p role="status">{result}</p>}
    </section>
  )
}
function ProjectChangesPanel({
  bridge,
  project,
  locale,
  active,
  comments = [],
  onAddComment,
  onRemoveComment,
}: ChangesPanelProps) {
  const t = messages[locale],
    [value, setValue] = useState<ProjectChanges | null>(null),
    [error, setError] = useState<ErrorCode | null>(null),
    [busy, setBusy] = useState(false),
    [revision, setRevision] = useState(0),
    [selected, setSelected] = useState<number | null>(null),
    [draft, setDraft] = useState('')
  useEffect(() => {
    let alive = true
    if (!active || !project) return
    void Promise.resolve().then(async () => {
      if (!alive) return
      setBusy(true)
      setValue(null)
      setError(null)
      try {
        const result = await bridge.projectChanges(project.id)
        if (alive) setValue(result)
      } catch (e) {
        if (alive) setError(errorCode(e))
      } finally {
        if (alive) setBusy(false)
      }
    })
    return () => {
      alive = false
    }
  }, [active, project, bridge, revision])
  const rows = value ? parseDiffLines(value.diff) : []
  function submit(row: DiffLine) {
    const text = draft.trim()
    if (!text || !onAddComment) return
    onAddComment({
      id: crypto.randomUUID(),
      diffLine: row.index,
      path: row.path,
      line: row.line,
      source: row.text,
      text,
    })
    setDraft('')
    setSelected(null)
  }
  return (
    <section hidden={!active} className="project-panel-content" aria-label={t.changes}>
      <p>{t.changeHint}</p>
      <button
        className="secondary-button"
        disabled={!project || busy}
        onClick={() => setRevision((r) => r + 1)}
      >
        {t.changeRefresh}
      </button>
      <GitActions bridge={bridge} project={project} locale={locale} />
      {!project && <p>{t.noProject}</p>}
      {busy && <p role="status">{t.loading}</p>}
      {error && <p role="alert">{t[`error_${error}`]}</p>}
      {value && rows.length > 0 && <p>{t.changesSelectLine}</p>}
      {value && (
        <>
          <pre className="project-status">{value.status || t.changeEmpty}</pre>
          {value.diffUnavailable && <p>{t.changeNoHead}</p>}
          <div className="project-diff diff-lines" role="group" aria-label="Git diff">
            {rows.map((row) => {
              const rowComments = comments.filter((comment) => comment.diffLine === row.index)
              return (
                <div key={row.index} className="diff-line-row">
                  <button
                    type="button"
                    className="diff-line"
                    aria-pressed={selected === row.index}
                    onClick={() => {
                      setSelected(selected === row.index ? null : row.index)
                      setDraft('')
                    }}
                  >
                    {row.text || ' '}
                  </button>
                  {selected === row.index && (
                    <div className="diff-comment-form">
                      <textarea
                        aria-label={t.changesCommentFor}
                        value={draft}
                        onChange={(event) => setDraft(event.target.value)}
                      />
                      <button
                        type="button"
                        className="text-action"
                        disabled={!draft.trim() || !onAddComment}
                        onClick={() => submit(row)}
                      >
                        {t.changesAddComment}
                      </button>
                    </div>
                  )}
                  {rowComments.map((comment) => (
                    <div key={comment.id} className="diff-comment">
                      <span>{comment.text}</span>
                      <button
                        type="button"
                        className="text-action"
                        disabled={!onRemoveComment}
                        onClick={() => onRemoveComment?.(comment.id)}
                      >
                        {t.changesRemoveComment}
                      </button>
                    </div>
                  ))}
                </div>
              )
            })}
          </div>
        </>
      )}
    </section>
  )
}
type PreviewPanelProps = {
  bridge: WorkspaceBridge
  project: Project | null
  file: TextFile | null
  locale: Locale
  active: boolean
}
export function PreviewPanel(props: PreviewPanelProps) {
  // A project change must retire the old UI request, including A → B → A.
  // The native window request is not replayed or assumed cancelled: it may
  // still finish for the old project, but cannot report success for this one.
  return <ProjectPreviewPanel key={props.project?.id ?? 'no-project'} {...props} />
}
function ProjectPreviewPanel({ bridge, project, file, locale, active }: PreviewPanelProps) {
  const t = messages[locale],
    [port, setPort] = useState('5173'),
    [busy, setBusy] = useState(false),
    [error, setError] = useState<ErrorCode | null>(null),
    [opened, setOpened] = useState(false)
  const html = file && /\.html?$/i.test(file.path) ? file : null
  async function open() {
    if (!project || busy) return
    setBusy(true)
    setError(null)
    setOpened(false)
    try {
      await bridge.openProjectPreview(project.id, Number(port))
      setOpened(true)
    } catch (e) {
      setError(errorCode(e))
    } finally {
      setBusy(false)
    }
  }
  return (
    <section hidden={!active} className="project-panel-content" aria-label={t.projectPreview}>
      <p>{t.previewHint}</p>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          void open()
        }}
      >
        <label>
          {t.previewPort}
          <input
            type="number"
            min={1024}
            max={65535}
            required
            value={port}
            onChange={(e) => setPort(e.target.value)}
            disabled={busy}
          />
        </label>
        <button
          className="secondary-button"
          disabled={
            busy ||
            !project ||
            bridge.environment !== 'native' ||
            !/^\d+$/.test(port) ||
            Number(port) < 1024 ||
            Number(port) > 65535
          }
        >
          {t.previewOpen}
        </button>
      </form>
      {opened && <p role="status">{t.previewOpened}</p>}
      {error && <p role="alert">{t[`error_${error}`]}</p>}
      <h4>{t.previewStatic}</h4>
      <p>{t.previewStaticHint}</p>
      {html && (
        <iframe
          title={html.path}
          sandbox=""
          referrerPolicy="no-referrer"
          srcDoc={
            "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src data:; form-action 'none'; base-uri 'none'\">" +
            html.content
          }
          className="static-project-preview"
        />
      )}
    </section>
  )
}
export function ActivityPanel({
  bridge,
  locale,
  active,
}: {
  bridge: WorkspaceBridge
  locale: Locale
  active: boolean
}) {
  const t = messages[locale]
  const [entries, setEntries] = useState<ActivityEntry[]>([])
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<ErrorCode | null>(null)
  const [revision, setRevision] = useState(0)
  const generation = useRef(0)
  const clearing = useRef(false)
  useEffect(() => {
    const counter = generation
    const token = ++counter.current
    if (!active) return
    void Promise.resolve().then(async () => {
      if (token !== counter.current) return
      setBusy(true)
      setError(null)
      setEntries([])
      try {
        const rows = await bridge.getActivity()
        if (
          !Array.isArray(rows) ||
          rows.length > 100 ||
          rows.some(
            (row) =>
              !row ||
              typeof row.id !== 'string' ||
              typeof row.operation !== 'string' ||
              typeof row.ok !== 'boolean' ||
              !Number.isSafeInteger(row.timeMs) ||
              row.timeMs < 0 ||
              row.timeMs > 8_640_000_000_000_000,
          )
        )
          throw { code: 'invalid_state' }
        if (token === counter.current) setEntries(rows)
      } catch (cause) {
        if (token === counter.current) setError(errorCode(cause))
      } finally {
        if (token === counter.current) setBusy(false)
      }
    })
    return () => {
      counter.current++
    }
  }, [active, bridge, revision])
  async function clear() {
    if (busy || clearing.current || !active) return
    clearing.current = true
    const token = generation.current
    setBusy(true)
    setError(null)
    try {
      await bridge.clearActivity()
      if (token === generation.current) {
        setEntries([])
        setRevision((value) => value + 1)
      }
    } catch (cause) {
      if (token === generation.current) setError(errorCode(cause))
    } finally {
      clearing.current = false
      if (token === generation.current) setBusy(false)
    }
  }
  return (
    <section
      hidden={!active}
      className="project-panel-content"
      aria-label={t.activity}
      aria-busy={busy}
    >
      <p>{t.activityHint}</p>
      {bridge.environment === 'fixture' && <p>{t.activityFixture}</p>}
      <button
        className="text-action"
        disabled={busy}
        onClick={() => setRevision((value) => value + 1)}
      >
        {t.refreshActivity}
      </button>
      <button
        className="text-action"
        disabled={busy || (!entries.length && !error)}
        onClick={() => void clear()}
      >
        {t.clearActivity}
      </button>
      {busy && <p role="status">{t.loading}</p>}
      {error && <p role="alert">{t[`error_${error}`]}</p>}
      {!busy && !error && !entries.length && <p>{t.activityEmpty}</p>}
      <ol className="activity-list">
        {entries.map((entry) => (
          <li key={entry.id}>
            <time dateTime={new Date(entry.timeMs).toISOString()}>
              {new Date(entry.timeMs).toLocaleString(locale)}
            </time>
            <span>{entry.operation}</span>
            <span>{entry.ok ? '✓' : '×'}</span>
          </li>
        ))}
      </ol>
    </section>
  )
}

export function AuditPanel({
  bridge,
  locale,
  active,
}: {
  bridge: WorkspaceBridge
  locale: Locale
  active: boolean
}) {
  const t = messages[locale]
  const [entries, setEntries] = useState<AuditEntry[]>([])
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<ErrorCode | null>(null)
  const [exported, setExported] = useState<string | null>(null)
  const [exportNotice, setExportNotice] = useState<'idle' | 'done' | 'cancelled'>('idle')
  const [revision, setRevision] = useState(0)
  const generation = useRef(0)
  const exporting = useRef(false)
  useEffect(() => {
    const counter = generation
    const token = ++counter.current
    if (!active) return
    void Promise.resolve().then(async () => {
      if (token !== counter.current) return
      setBusy(true)
      setError(null)
      setExported(null)
      setExportNotice('idle')
      try {
        const rows = bridge.auditEntries ? await bridge.auditEntries(200) : []
        if (
          !Array.isArray(rows) ||
          rows.some(
            (row) =>
              !row ||
              !Number.isSafeInteger(row.seq) ||
              row.seq < 0 ||
              !Number.isSafeInteger(row.timeMs) ||
              row.timeMs < 0 ||
              row.timeMs > 8_640_000_000_000_000 ||
              typeof row.actor !== 'string' ||
              typeof row.action !== 'string' ||
              typeof row.target !== 'string' ||
              typeof row.decision !== 'string' ||
              (row.ruleId !== null && typeof row.ruleId !== 'string') ||
              typeof row.ok !== 'boolean',
          )
        )
          throw { code: 'invalid_state' }
        if (token === counter.current) setEntries(rows)
      } catch (cause) {
        if (token === counter.current) setError(errorCode(cause))
      } finally {
        if (token === counter.current) setBusy(false)
      }
    })
    return () => {
      counter.current++
    }
  }, [active, bridge, revision])
  async function exportLog() {
    if (busy || exporting.current || !active || !bridge.exportAuditLog) return
    exporting.current = true
    const token = generation.current
    setBusy(true)
    setError(null)
    try {
      const path = await bridge.exportAuditLog()
      if (token === generation.current) {
        if (path === null) {
          setExported(null)
          setExportNotice('cancelled')
        } else {
          setExported(path)
          setExportNotice('done')
        }
      }
    } catch (cause) {
      if (token === generation.current) setError(errorCode(cause))
    } finally {
      exporting.current = false
      if (token === generation.current) setBusy(false)
    }
  }
  return (
    <section
      hidden={!active}
      className="project-panel-content"
      aria-label={t.auditTitle}
      aria-busy={busy}
    >
      <p>{t.auditHint}</p>
      <button
        className="text-action"
        disabled={busy}
        onClick={() => setRevision((value) => value + 1)}
      >
        {t.refreshActivity}
      </button>
      <button
        className="text-action"
        disabled={busy || !bridge.exportAuditLog}
        onClick={() => void exportLog()}
      >
        {t.auditExport}
      </button>
      {busy && <p role="status">{t.loading}</p>}
      {error && <p role="alert">{t[`error_${error}`]}</p>}
      {exportNotice === 'done' && exported && (
        <p role="status">
          {t.auditExported}: {exported}
        </p>
      )}
      {exportNotice === 'cancelled' && <p role="status">{t.auditExportCancelled}</p>}
      {!busy && !error && !entries.length && <p>{t.auditEmpty}</p>}
      <ol className="audit-list">
        {entries.map((entry) => (
          <li key={entry.seq}>
            <time dateTime={new Date(entry.timeMs).toISOString()}>
              {new Date(entry.timeMs).toLocaleString(locale)}
            </time>
            <span>{entry.actor}</span>
            <span>{entry.action}</span>
            <span>{entry.target}</span>
            <span>{entry.decision}</span>
            <span>{entry.ok ? '✓' : '×'}</span>
          </li>
        ))}
      </ol>
    </section>
  )
}
type CheckpointPanelProps = {
  bridge: WorkspaceBridge
  project: Project | null
  locale: Locale
  active: boolean
}
export function CheckpointPanel(props: CheckpointPanelProps) {
  // Retire cached snapshots and in-flight requests at every project boundary.
  return <ProjectCheckpointPanel key={props.project?.id ?? 'no-project'} {...props} />
}
function ProjectCheckpointPanel({ bridge, project, locale, active }: CheckpointPanelProps) {
  const t = messages[locale]
  const [snapshots, setSnapshots] = useState<CheckpointSnapshot[]>([])
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<ErrorCode | null>(null)
  const [restored, setRestored] = useState(false)
  const [revision, setRevision] = useState(0)
  const generation = useRef(0)
  useEffect(() => {
    const counter = generation
    const token = ++counter.current
    if (!active || !project) return
    void Promise.resolve().then(async () => {
      if (token !== counter.current) return
      setBusy(true)
      setError(null)
      try {
        const rows = bridge.checkpointList ? await bridge.checkpointList(project.id) : []
        if (token === counter.current) setSnapshots(rows)
      } catch (cause) {
        if (token === counter.current) setError(errorCode(cause))
      } finally {
        if (token === counter.current) setBusy(false)
      }
    })
    return () => {
      counter.current++
    }
  }, [active, project, bridge, revision])
  async function restore(snapshotId: string) {
    if (busy || !project || !bridge.checkpointRestore) return
    const token = generation.current
    setBusy(true)
    setError(null)
    setRestored(false)
    try {
      await bridge.checkpointRestore(project.id, snapshotId)
      if (token === generation.current) {
        setRestored(true)
        setRevision((value) => value + 1)
      }
    } catch (cause) {
      if (token === generation.current) setError(errorCode(cause))
    } finally {
      if (token === generation.current) setBusy(false)
    }
  }
  return (
    <section
      hidden={!active}
      className="project-panel-content"
      aria-label={t.historyTitle}
      aria-busy={busy}
    >
      <p>{t.historyHint}</p>
      <button
        className="text-action"
        disabled={busy || !project}
        onClick={() => {
          setRestored(false)
          setRevision((value) => value + 1)
        }}
      >
        {t.refreshActivity}
      </button>
      {!project && <p>{t.noProject}</p>}
      {busy && <p role="status">{t.loading}</p>}
      {error && <p role="alert">{t[`error_${error}`]}</p>}
      {restored && !busy && <p role="status">{t.historyRestored}</p>}
      {!busy && !error && project && !snapshots.length && <p>{t.historyEmpty}</p>}
      <ol className="checkpoint-list">
        {snapshots.map((snapshot) => (
          <li key={snapshot.id}>
            <time dateTime={new Date(snapshot.timeMs).toISOString()}>
              {new Date(snapshot.timeMs).toLocaleString(locale)}
            </time>
            <span>{snapshot.label}</span>
            <button
              className="text-action"
              disabled={busy || !bridge.checkpointRestore}
              onClick={() => void restore(snapshot.id)}
            >
              {t.historyRestore}
            </button>
          </li>
        ))}
      </ol>
    </section>
  )
}
type MemoryPanelProps = {
  bridge: WorkspaceBridge
  project: Project | null
  locale: Locale
  active: boolean
  memory: MemoryFile | null
  onSaved: (memory: MemoryFile) => void
}
export function MemoryPanel(props: MemoryPanelProps) {
  // Retire cached drafts and pending saves at every project boundary.
  return <ProjectMemoryPanel key={props.project?.id ?? 'no-project'} {...props} />
}
function ProjectMemoryPanel({
  bridge,
  project,
  locale,
  active,
  memory,
  onSaved,
}: MemoryPanelProps) {
  const t = messages[locale]
  const [draft, setDraft] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<ErrorCode | null>(null)
  const [saved, setSaved] = useState(false)
  const generation = useRef(0)
  useEffect(() => {
    const counter = generation
    const token = ++counter.current
    void Promise.resolve().then(() => {
      if (token !== counter.current) return
      setDraft(memory?.content ?? '')
    })
    return () => {
      counter.current++
    }
  }, [memory])
  async function save() {
    if (busy || !project || !bridge.memorySave) return
    const token = generation.current
    setBusy(true)
    setError(null)
    setSaved(false)
    try {
      await bridge.memorySave(project.id, draft)
      if (token === generation.current) {
        // Saving always writes the canonical TRULEK.md entry point.
        onSaved({ path: 'TRULEK.md', content: draft })
        setSaved(true)
      }
    } catch (cause) {
      if (token === generation.current) setError(errorCode(cause))
    } finally {
      if (token === generation.current) setBusy(false)
    }
  }
  return (
    <section
      hidden={!active}
      className="project-panel-content"
      aria-label={t.memoryTitle}
      aria-busy={busy}
    >
      <p>{t.memoryHint}</p>
      {!project && <p>{t.noProject}</p>}
      {project && (
        <textarea
          className="memory-editor"
          aria-label={t.memoryTitle}
          value={draft}
          disabled={busy || !bridge.memorySave}
          onChange={(event) => {
            setDraft(event.target.value)
            setSaved(false)
          }}
        />
      )}
      <button
        className="text-action"
        disabled={busy || !project || !bridge.memorySave}
        onClick={() => void save()}
      >
        {t.memorySave}
      </button>
      {busy && <p role="status">{t.loading}</p>}
      {error && <p role="alert">{t[`error_${error}`]}</p>}
      {saved && !busy && <p role="status">{t.memorySaved}</p>}
    </section>
  )
}

type WorktreePanelProps = {
  bridge: WorkspaceBridge
  project: Project | null
  locale: Locale
  active: boolean
  onOpenProject: (project: Project) => void
}
export function WorktreePanel(props: WorktreePanelProps) {
  // Retire cached rows and pending requests at every project boundary.
  return <ProjectWorktreePanel key={props.project?.id ?? 'no-project'} {...props} />
}
function ProjectWorktreePanel({
  bridge,
  project,
  locale,
  active,
  onOpenProject,
}: WorktreePanelProps) {
  const t = messages[locale]
  const [rows, setRows] = useState<WorktreeInfo[]>([])
  const [name, setName] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<ErrorCode | null>(null)
  const generation = useRef(0)
  useEffect(() => {
    const counter = generation
    const token = ++counter.current
    void Promise.resolve().then(async () => {
      const call = bridge.worktreeList
      if (!call || !project || !active) return
      try {
        const list = await call(project.id)
        if (token !== counter.current) return
        setRows(list)
        setError(null)
      } catch (cause) {
        if (token === counter.current) setError(errorCode(cause))
      }
    })
    return () => {
      counter.current++
    }
  }, [bridge, project, active])
  async function run(action: () => Promise<void>) {
    const token = generation.current
    setBusy(true)
    setError(null)
    try {
      await action()
    } catch (cause) {
      if (token === generation.current) setError(errorCode(cause))
    } finally {
      if (token === generation.current) setBusy(false)
    }
  }
  function create() {
    const call = bridge.worktreeAdd
    if (!call || !project || busy) return
    const trimmed = name.trim()
    if (!trimmed) return
    void run(async () => {
      const info = await call(project.id, trimmed)
      setName('')
      setRows((prev) =>
        [...prev.filter((row) => row.name !== info.name), info].sort((a, b) =>
          a.name.localeCompare(b.name),
        ),
      )
    })
  }
  function openWorktree(row: WorktreeInfo) {
    const call = bridge.worktreeOpen
    if (!call || !project || busy) return
    void run(async () => {
      const next = await call(project.id, row.name)
      onOpenProject(next)
    })
  }
  function removeWorktree(row: WorktreeInfo) {
    const call = bridge.worktreeRemove
    if (!call || !project || busy) return
    void run(async () => {
      await call(project.id, row.name)
      setRows((prev) => prev.filter((entry) => entry.name !== row.name))
    })
  }
  return (
    <section
      hidden={!active}
      className="project-panel-content"
      aria-label={t.worktreeTitle}
      aria-busy={busy}
    >
      <p>{t.worktreeHint}</p>
      {!project && <p>{t.noProject}</p>}
      {project && (
        <>
          <div className="worktree-form">
            <input
              aria-label={t.worktreeName}
              value={name}
              disabled={busy || !bridge.worktreeAdd}
              onChange={(event) => setName(event.target.value)}
            />
            <button
              className="text-action"
              disabled={busy || !name.trim() || !bridge.worktreeAdd}
              onClick={create}
            >
              {t.worktreeCreate}
            </button>
          </div>
          <ul className="worktree-list">
            {rows.map((row) => (
              <li key={row.name}>
                <span className="worktree-entry">
                  <strong>{row.name}</strong>
                  <small title={row.path}>
                    {row.branch} · {row.head.slice(0, 8)}
                  </small>
                </span>
                <button
                  className="text-action"
                  disabled={busy || !bridge.worktreeOpen}
                  onClick={() => openWorktree(row)}
                >
                  {t.worktreeOpen}
                </button>
                <button
                  className="text-action"
                  disabled={busy || !bridge.worktreeRemove}
                  onClick={() => removeWorktree(row)}
                >
                  {t.worktreeRemove}
                </button>
              </li>
            ))}
          </ul>
          {!rows.length && <p>{t.worktreeEmpty}</p>}
        </>
      )}
      {busy && <p role="status">{t.loading}</p>}
      {error && <p role="alert">{t[`error_${error}`]}</p>}
    </section>
  )
}
