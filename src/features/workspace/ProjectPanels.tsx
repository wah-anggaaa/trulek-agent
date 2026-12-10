import { useEffect, useState } from 'react'
import { messages } from '../../i18n/messages'
import {
  errorCode,
  type ErrorCode,
  type Locale,
  type Project,
  type ProjectChanges,
  type TextFile,
  type WorkspaceBridge,
} from '../../lib/contracts'
export type ActivityEntry = { id: number; time: string; operation: string; ok: boolean }
export function ChangesPanel({
  bridge,
  project,
  locale,
  active,
}: {
  bridge: WorkspaceBridge
  project: Project | null
  locale: Locale
  active: boolean
}) {
  const t = messages[locale],
    [value, setValue] = useState<ProjectChanges | null>(null),
    [error, setError] = useState<ErrorCode | null>(null),
    [busy, setBusy] = useState(false),
    [revision, setRevision] = useState(0)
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
      {!project && <p>{t.noProject}</p>}
      {busy && <p role="status">{t.loading}</p>}
      {error && <p role="alert">{t[`error_${error}`]}</p>}
      {value && (
        <>
          <pre className="project-status">{value.status || t.changeEmpty}</pre>
          {value.diffUnavailable && <p>{t.changeNoHead}</p>}
          <pre className="project-diff" tabIndex={0} aria-label="Git diff">
            {value.diff}
          </pre>
        </>
      )}
    </section>
  )
}
export function PreviewPanel({
  bridge,
  project,
  file,
  locale,
  active,
}: {
  bridge: WorkspaceBridge
  project: Project | null
  file: TextFile | null
  locale: Locale
  active: boolean
}) {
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
  entries,
  locale,
  active,
  onClear,
}: {
  entries: ActivityEntry[]
  locale: Locale
  active: boolean
  onClear: () => void
}) {
  const t = messages[locale]
  return (
    <section hidden={!active} className="project-panel-content" aria-label={t.activity}>
      <p>{t.activityHint}</p>
      <button className="text-action" disabled={!entries.length} onClick={onClear}>
        {t.clearActivity}
      </button>
      {!entries.length && <p>{t.activityEmpty}</p>}
      <ol className="activity-list">
        {entries.map((entry) => (
          <li key={entry.id}>
            <time>{entry.time}</time>
            <span>{entry.operation}</span>
            <span>{entry.ok ? '✓' : '×'}</span>
          </li>
        ))}
      </ol>
    </section>
  )
}
