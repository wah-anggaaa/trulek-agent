import { useEffect, useRef, useState } from 'react'
import { Terminal } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import '@xterm/xterm/css/xterm.css'
import { messages } from '../../i18n/messages'
import {
  errorCode,
  type ErrorCode,
  type Locale,
  type Project,
  type ShellChoice,
  type ShellDialect,
  type ShellSelection,
  type ShellSettings,
  type TerminalInfo,
  type WorkspaceBridge,
} from '../../lib/contracts'
export function TerminalWorkspace({
  bridge,
  project,
  locale,
  active,
  onSettings,
}: {
  bridge: WorkspaceBridge
  project: Project | null
  locale: Locale
  active: boolean
  onSettings: () => void
}) {
  const t = messages[locale],
    host = useRef<HTMLDivElement>(null)
  const [sessions, setSessions] = useState<TerminalInfo[]>([]),
    [selected, setSelected] = useState<string | null>(null),
    [settings, setSettings] = useState<ShellSettings | null>(null),
    [choice, setChoice] = useState('default'),
    [path, setPath] = useState(''),
    [dialect, setDialect] = useState<ShellDialect>('posix'),
    [busy, setBusy] = useState(false),
    [error, setError] = useState<ErrorCode | null>(null)
  const lock = useRef(false)
  useEffect(() => {
    let alive = true
    if (active && bridge.environment === 'native') {
      void bridge
        .terminalList()
        .then((rows) => {
          if (alive) setSessions(rows)
        })
        .catch((e) => {
          if (alive) setError(errorCode(e))
        })
      void bridge
        .shellSettings()
        .then((s) => {
          if (alive) setSettings(s)
        })
        .catch((e) => {
          if (alive) setError(errorCode(e))
        })
    }
    return () => {
      alive = false
    }
  }, [active, bridge])
  useEffect(() => {
    if (!active || !selected || !host.current) return
    let alive = true,
      cursor = 0,
      queued = 0,
      inputFailed = false,
      timer: ReturnType<typeof setTimeout> | undefined
    let input = Promise.resolve()
    const terminal = new Terminal({
      cursorBlink: true,
      screenReaderMode: true,
      scrollback: 3000,
      fontFamily: 'monospace',
      fontSize: 13,
      theme: { background: '#171614', foreground: '#e7e1d8' },
      allowProposedApi: false,
      disableStdin: false,
      convertEol: false,
    })
    const fit = new FitAddon()
    terminal.loadAddon(fit)
    terminal.open(host.current)
    const resize = () => {
      if (!alive) return
      try {
        fit.fit()
        void bridge
          .terminalResize(
            selected,
            Math.min(500, Math.max(2, terminal.cols)),
            Math.min(200, Math.max(2, terminal.rows)),
          )
          .catch((e) => {
            inputFailed = true
            terminal.options.disableStdin = true
            if (alive) setError(errorCode(e))
          })
      } catch {
        /* hidden or zero-sized view: next observer delivery retries layout only */
      }
    }
    const observer = new ResizeObserver(resize)
    observer.observe(host.current)
    resize()
    const keys = terminal.onData((data) => {
      if (queued + data.length > 16384) {
        setError('busy')
        return
      }
      let chunk = ''
      const chunks: string[] = []
      for (const char of data) {
        chunk += char
        if (chunk.length >= 1000) {
          chunks.push(chunk)
          chunk = ''
        }
      }
      if (chunk) chunks.push(chunk)
      for (const text of chunks) {
        queued += text.length
        input = input
          .then(async () => {
            if (alive && !inputFailed) await bridge.terminalInput(selected, text)
          })
          .catch((e) => {
            if (alive) setError(errorCode(e))
          })
          .finally(() => {
            queued -= text.length
          })
      }
    })
    const poll = async () => {
      try {
        const value = await bridge.terminalPoll(selected, cursor)
        if (!alive) return
        if (value.truncated) terminal.writeln(`\r\n[${t.terminalBufferLost}]`)
        if (value.bytes.length) terminal.write(new Uint8Array(value.bytes))
        cursor = value.cursor
        if (value.done) {
          terminal.options.disableStdin = true
          terminal.writeln(`\r\n[${t.terminalExit}: ${value.exitCode ?? '?'}]`)
          setSessions((old) =>
            old.map((s) => (s.id === selected ? { ...s, exitCode: value.exitCode } : s)),
          )
          return
        }
      } catch (e) {
        if (alive) setError(errorCode(e))
        return
      }
      if (alive) timer = setTimeout(() => void poll(), 80)
    }
    void poll()
    terminal.focus()
    return () => {
      alive = false
      if (timer) clearTimeout(timer)
      keys.dispose()
      observer.disconnect()
      terminal.dispose()
    }
  }, [active, selected, bridge, t.terminalBufferLost, t.terminalExit])
  async function start() {
    if (!project || lock.current || bridge.environment !== 'native') return
    if (!window.confirm(`${t.terminalWarning}\n\n${project.path}`)) return
    lock.current = true
    setBusy(true)
    setError(null)
    try {
      const selection: ShellSelection | null =
        choice === 'default'
          ? null
          : choice === 'custom'
            ? { shell: 'custom', path, dialect }
            : { shell: choice as ShellChoice }
      const info = await bridge.terminalStart(project.id, selection, 80, 24, true)
      setSessions((old) => [...old, info])
      setSelected(info.id)
    } catch (e) {
      setError(errorCode(e))
    } finally {
      lock.current = false
      setBusy(false)
    }
  }
  async function close(id: string) {
    if (lock.current) return
    if (!window.confirm(t.closeTerminal + '?')) return
    lock.current = true
    setBusy(true)
    try {
      await bridge.terminalClose(id)
      setSessions((old) => old.filter((s) => s.id !== id))
      if (id === selected) setSelected(null)
    } catch (e) {
      setError(errorCode(e))
    } finally {
      lock.current = false
      setBusy(false)
    }
  }
  return (
    <section className="terminal-workspace" hidden={!active} aria-label={t.terminal}>
      <div className="terminal-toolbar">
        <label>
          {t.terminalShell}
          <select value={choice} onChange={(e) => setChoice(e.target.value)} disabled={busy}>
            <option value="default">{t.savedDefault}</option>
            {settings?.options.map((o) => (
              <option key={o.shell} value={o.shell} disabled={!o.path}>
                {o.label}
                {o.path ? '' : ` · ${t.shellUnavailable}`}
              </option>
            ))}
            <option value="custom">{t.shellCustom}</option>
          </select>
        </label>
        <button
          className="secondary-button"
          disabled={
            !project ||
            busy ||
            bridge.environment !== 'native' ||
            sessions.length >= 4 ||
            (choice === 'custom' && !path)
          }
          onClick={() => void start()}
        >
          {t.newTerminal}
        </button>
        <button className="text-action" onClick={onSettings}>
          {t.shellSettings}
        </button>
      </div>
      {choice === 'custom' && (
        <div className="terminal-toolbar">
          <label>
            {t.shellPath}
            <input
              value={path}
              onChange={(e) => setPath(e.target.value)}
              maxLength={4096}
              spellCheck={false}
            />
          </label>
          <label>
            {t.shellDialect}
            <select value={dialect} onChange={(e) => setDialect(e.target.value as ShellDialect)}>
              <option value="posix">POSIX</option>
              <option value="powershell">PowerShell</option>
              <option value="cmd">CMD</option>
            </select>
          </label>
        </div>
      )}
      <p className="terminal-policy">
        {t.nativeShell} ·{' '}
        {sessions.find((s) => s.id === selected)?.cwd ?? project?.path ?? t.noProject}
      </p>
      <div className="terminal-session-list" role="group" aria-label={t.terminalSession}>
        {sessions.map((s) => (
          <span key={s.id}>
            <button
              className={`text-action ${selected === s.id ? 'selected' : ''}`}
              aria-pressed={selected === s.id}
              onClick={() => {
                setSelected(s.id)
                setError(null)
              }}
            >
              {s.shell} · {s.id.slice(0, 6)}
              {s.exitCode !== null ? ` [${s.exitCode}]` : ''}
            </button>
            <button
              className="icon-button"
              aria-label={`${t.closeTerminal} ${s.id.slice(0, 6)}`}
              disabled={busy}
              onClick={() => void close(s.id)}
            >
              ×
            </button>
          </span>
        ))}
      </div>
      {error && (
        <p className="settings-error" role="alert">
          {t[`error_${error}`]}
        </p>
      )}
      {!selected && <p>{t.terminalEmpty}</p>}
      <div
        ref={host}
        className="terminal-screen"
        role="region"
        hidden={!selected}
        aria-label={t.terminalOutput}
      />
    </section>
  )
}
