import { useCallback, useEffect, useRef, useState } from 'react'
import { messages } from '../../i18n/messages'
import {
  errorCode,
  type ErrorCode,
  type Locale,
  type ShellChoice,
  type ShellDialect,
  type ShellPreferences,
  type ShellSelection,
  type ShellSettings,
  type WorkspaceBridge,
} from '../../lib/contracts'

function validShellSelection(value: ShellSelection) {
  return (
    value.shell !== 'custom' ||
    (!!value.path &&
      value.path.length <= 4096 &&
      !/\p{Cc}/u.test(value.path) &&
      /^(\/|[A-Za-z]:\\|\\\\)/.test(value.path) &&
      !!value.dialect)
  )
}
export function ShellSettingsPanel({
  bridge,
  locale,
  active,
}: {
  bridge: WorkspaceBridge
  locale: Locale
  active: boolean
}) {
  const t = messages[locale]
  const [saved, setSaved] = useState<ShellSettings | null>(null)
  const [editor, setEditor] = useState<ShellPreferences>({
    terminal: { shell: 'auto' },
    agent: { shell: 'auto' },
  })
  const [busy, setBusy] = useState(false),
    [dirty, setDirty] = useState(false),
    [notice, setNotice] = useState(false)
  const [error, setError] = useState<ErrorCode | null>(null)
  const dirtyRef = useRef(false),
    locked = useRef(false),
    alive = useRef(false),
    generation = useRef(0)
  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
    }
  }, [])
  const load = useCallback(async () => {
    if (locked.current) return
    locked.current = true
    setBusy(true)
    setError(null)
    const token = ++generation.current
    try {
      const value = await bridge.shellSettings()
      if (!alive.current || token !== generation.current) return
      setSaved(value)
      if (!dirtyRef.current) setEditor(value.preferences)
    } catch (cause) {
      if (alive.current && token === generation.current) setError(errorCode(cause))
    } finally {
      locked.current = false
      if (alive.current) setBusy(false)
    }
  }, [bridge])
  useEffect(() => {
    let current = true
    if (active)
      void Promise.resolve().then(() => {
        if (current) void load()
      })
    return () => {
      current = false
    }
  }, [active, load])
  function edit(lane: 'terminal' | 'agent', value: ShellSelection) {
    dirtyRef.current = true
    setDirty(true)
    setNotice(false)
    setError(null)
    setEditor((old) => ({ ...old, [lane]: value }))
  }
  async function browse(lane: 'terminal' | 'agent') {
    if (locked.current) return
    locked.current = true
    setBusy(true)
    setError(null)
    const selection = editor[lane]
    try {
      const path = await bridge.pickShellExecutable()
      if (alive.current && path) edit(lane, { ...selection, path })
    } catch (cause) {
      if (alive.current) setError(errorCode(cause))
    } finally {
      locked.current = false
      if (alive.current) setBusy(false)
    }
  }
  async function save() {
    if (
      locked.current ||
      !validShellSelection(editor.terminal) ||
      !validShellSelection(editor.agent)
    )
      return
    locked.current = true
    setBusy(true)
    setError(null)
    setNotice(false)
    try {
      const value = await bridge.setShellPreferences(editor)
      if (!alive.current) return
      setSaved(value)
      setEditor(value.preferences)
      dirtyRef.current = false
      setDirty(false)
      setNotice(true)
    } catch (cause) {
      if (alive.current) setError(errorCode(cause))
    } finally {
      locked.current = false
      if (alive.current) setBusy(false)
    }
  }
  const disabled = busy || !saved || bridge.environment !== 'native'
  return (
    <section hidden={!active} aria-label={t.shellSettings} aria-busy={busy}>
      <p>{t.shellStage}</p>
      <p>{t.shellScopeHint}</p>
      {bridge.environment !== 'native' && <p>{t.shellPreview}</p>}
      <form
        onSubmit={(e) => {
          e.preventDefault()
          void save()
        }}
      >
        {(['terminal', 'agent'] as const).map((lane) => {
          const selection = editor[lane],
            title = lane === 'terminal' ? t.shellTerminal : t.shellAgent
          return (
            <fieldset key={lane} className="shell-settings-lane provider-form" disabled={disabled}>
              <legend>{title}</legend>
              <label>
                {title}
                <select
                  value={selection.shell}
                  onChange={(e) => {
                    const shell = e.target.value as ShellChoice
                    edit(
                      lane,
                      shell === 'custom' ? { shell, path: '', dialect: 'posix' } : { shell },
                    )
                  }}
                >
                  <option value="auto">{t.shellAuto}</option>
                  {saved?.options.map((option) => (
                    <option key={option.shell} value={option.shell} disabled={!option.path}>
                      {option.label}
                      {!option.path ? ` · ${t.shellUnavailable}` : ''}
                    </option>
                  ))}
                  {selection.shell !== 'auto' &&
                    selection.shell !== 'custom' &&
                    !saved?.options.some((o) => o.shell === selection.shell) && (
                      <option value={selection.shell} disabled>
                        {selection.shell} · {t.shellUnavailable}
                      </option>
                    )}
                  <option value="custom">{t.shellCustom}</option>
                </select>
              </label>
              {selection.shell === 'custom' && (
                <>
                  <label>
                    {t.shellPath}
                    <input
                      value={selection.path || ''}
                      maxLength={4096}
                      spellCheck={false}
                      autoComplete="off"
                      autoCapitalize="off"
                      aria-invalid={!validShellSelection(selection)}
                      onChange={(e) => edit(lane, { ...selection, path: e.target.value })}
                    />
                  </label>
                  <button
                    type="button"
                    className="secondary-button"
                    onClick={() => void browse(lane)}
                  >
                    {t.shellBrowse}
                  </button>
                  <label>
                    {t.shellDialect}
                    <select
                      value={selection.dialect}
                      onChange={(e) =>
                        edit(lane, { ...selection, dialect: e.target.value as ShellDialect })
                      }
                    >
                      <option value="posix">POSIX (Bash / Zsh / sh)</option>
                      <option value="powershell">PowerShell</option>
                      <option value="cmd">CMD</option>
                    </select>
                  </label>
                  <p>{t.shellManualHint}</p>
                </>
              )}
              {saved && (
                <p className="shell-resolved-path">
                  {saved[lane].path ? `${t.shellResolved}: ${saved[lane].path}` : t.shellMissing}
                </p>
              )}
            </fieldset>
          )
        })}
        {dirty && <p>{t.shellUnsaved}</p>}
        {notice && <p role="status">{t.shellSaved}</p>}
        {error && (
          <p className="settings-error" role="alert">
            {t[`error_${error}`]}
          </p>
        )}
        <div className="settings-actions">
          <button
            className="primary-button"
            disabled={
              disabled ||
              !dirty ||
              !validShellSelection(editor.terminal) ||
              !validShellSelection(editor.agent)
            }
          >
            {t.shellSave}
          </button>
          <button
            type="button"
            className="secondary-button"
            disabled={busy}
            onClick={() => void load()}
          >
            {saved ? t.shellRefresh : t.shellLoad}
          </button>
          <button
            type="button"
            className="text-action"
            disabled={busy || !saved || !dirty}
            onClick={() => {
              if (saved) setEditor(saved.preferences)
              dirtyRef.current = false
              setDirty(false)
              setNotice(false)
              setError(null)
            }}
          >
            {t.shellReset}
          </button>
        </div>
      </form>
    </section>
  )
}
