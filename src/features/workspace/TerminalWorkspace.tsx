import { Plus } from 'lucide-react'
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
  type TerminalInfo,
  type WorkspaceBridge,
} from '../../lib/contracts'
export function TerminalWorkspace({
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
    host = useRef<HTMLDivElement>(null)
  const [sessions, setSessions] = useState<TerminalInfo[]>([]),
    [selected, setSelected] = useState<string | null>(null),
    [busy, setBusy] = useState(false),
    [error, setError] = useState<ErrorCode | null>(null)
  const lock = useRef(false)
  const uncertainInput = useRef(new Set<string>())
  const [inputWarning, setInputWarning] = useState(false)
  const [disconnected, setDisconnected] = useState(false)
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
    }
    return () => {
      alive = false
    }
  }, [active, bridge])
  useEffect(() => {
    if (!active || !selected || !host.current) return
    const failedTerminals = uncertainInput.current
    let alive = true,
      cursor = 0,
      queued = 0,
      inputFailed = failedTerminals.has(selected),
      failures = 0,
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
      disableStdin: true,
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
      if (inputFailed || outputDisconnected) return
      if (queued + data.length > 16384) {
        inputFailed = true
        failedTerminals.add(selected)
        terminal.options.disableStdin = true
        setInputWarning(true)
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
            if (alive && !inputFailed) {
              if (outputDisconnected) throw { code: 'io' }
              await bridge.terminalInput(selected, text)
            }
          })
          .catch((e) => {
            inputFailed = true
            failedTerminals.add(selected)
            if (alive) setInputWarning(true)
            terminal.options.disableStdin = true
            if (alive) setError(errorCode(e))
          })
          .finally(() => {
            queued -= text.length
          })
      }
    })
    let outputDisconnected = true
    const poll = async () => {
      try {
        const value = await bridge.terminalPoll(selected, cursor)
        if (!alive) return
        failures = 0
        outputDisconnected = false
        setDisconnected(false)
        if (!inputFailed) setError(null)
        terminal.options.disableStdin = inputFailed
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
        if (!alive) return
        outputDisconnected = true
        setDisconnected(true)
        terminal.options.disableStdin = true
        setError(errorCode(e))
        if (errorCode(e) !== 'not_found' && ++failures <= 3)
          timer = setTimeout(() => void poll(), 250 * 2 ** (failures - 1))
        return
      }
      if (alive) timer = setTimeout(() => void poll(), 80)
    }
    setInputWarning(inputFailed)
    setDisconnected(false)
    void poll()
    terminal.focus()
    return () => {
      // Cleanup can discard the remainder of a paste while an earlier chunk
      // is already in flight. Keep that uncertainty across tab/language changes.
      if (queued > 0) failedTerminals.add(selected)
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
      const info = await bridge.terminalStart(project.id, null, 80, 24, true)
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
      uncertainInput.current.delete(id)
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
      <div className="terminal-frame">
        <div className="terminal-session-list" role="group" aria-label={t.terminalSession}>
          {sessions.map((s) => (
            <span key={s.id} className="terminal-session">
              <button
                className="terminal-session-title"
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
          <button
            type="button"
            className="icon-button terminal-add"
            aria-label={t.newTerminal}
            title={t.newTerminal}
            disabled={!project || busy || bridge.environment !== 'native' || sessions.length >= 4}
            onClick={() => void start()}
          >
            <Plus size={16} />
          </button>
        </div>
        {selected && inputWarning && <p role="alert">{t.terminalInputUncertain}</p>}
        {selected && disconnected && <p role="status">{t.terminalDisconnected}</p>}
        {error && (
          <p className="settings-error" role="alert">
            {t[`error_${error}`]}
          </p>
        )}
        {!selected && (
          <p className="terminal-empty">
            {bridge.environment !== 'native'
              ? t.terminalPreviewOnly
              : project
                ? t.terminalEmpty
                : t.noProject}
          </p>
        )}
        <div
          ref={host}
          className="terminal-screen"
          role="region"
          hidden={!selected}
          aria-label={t.terminalOutput}
        />
      </div>
    </section>
  )
}
