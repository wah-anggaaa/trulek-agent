import { ShellSettingsPanel } from './ShellSettings'
import { ModelCatalog } from './ModelCatalog'
import { CredentialControls } from './CredentialControls'
import { PermissionsSection } from './PermissionsSection'
import { useCallback, useEffect, useRef, useState } from 'react'
import {
  Bell,
  Gauge,
  Globe2,
  Info,
  LockKeyhole,
  Search,
  Settings2,
  ShieldCheck,
  SlidersHorizontal,
} from 'lucide-react'
import { applyMotion, readMotion, type MotionSpeed } from '../../lib/motion'
import { notificationsEnabled, setNotificationsEnabled } from '../../lib/notify'
import { messages } from '../../i18n/messages'
import {
  errorCode,
  validModel,
  validCustom,
  PROVIDERS,
  providerBase,
  type ErrorCode,
  type Locale,
  type ProviderConfig,
  type ProviderPreset,
  type ProviderStatus,
  type WorkspaceBridge,
} from '../../lib/contracts'

export type SettingsSection =
  'general' | 'provider' | 'shell' | 'connection' | 'permissions' | 'about'
type Props = {
  bridge: WorkspaceBridge
  open: boolean
  section: SettingsSection
  onSection: (section: SettingsSection) => void
  locale: Locale
  localeBusy: boolean
  onLocale: (locale: Locale) => void
  onStatus: (status: ProviderStatus | null) => void
  projectId: string | null
}
const emptyConfig: ProviderConfig = { preset: 'open_ai', model: '' }
export function SettingsContent({
  bridge,
  open,
  section,
  onSection,
  locale,
  localeBusy,
  onLocale,
  onStatus,
  projectId,
}: Props) {
  const t = messages[locale]
  const [search, setSearch] = useState('')
  const [motion, setMotion] = useState<MotionSpeed>(() => readMotion())
  const [notifyOn, setNotifyOn] = useState(() => notificationsEnabled())
  const [status, setStatus] = useState<ProviderStatus | null>(null)
  const [editor, setEditor] = useState<ProviderConfig>(emptyConfig)
  const [pending, setPending] = useState(false)
  const [credentialBusy, setCredentialBusy] = useState(false)
  const [modelRevision, setModelRevision] = useState(0)
  const [modelsBusy, setModelsBusy] = useState(false)
  const invalidateCredential = useCallback(() => {
    setModelRevision((n) => n + 1)
    setStatus(null)
    onStatus(null)
  }, [onStatus])
  const [error, setError] = useState<ErrorCode | null>(null)
  const [notice, setNotice] = useState<'saved' | 'cleared' | null>(null)
  const dirty = useRef(false)
  const locked = useRef(false)
  const generation = useRef(0)
  const [dirtyView, setDirtyView] = useState(false)
  function edit(next: ProviderConfig) {
    dirty.current = true
    setDirtyView(true)
    setEditor(next)
    setNotice(null)
  }
  useEffect(() => {
    if (!open || locked.current) return
    let alive = true
    const token = ++generation.current
    setPending(true)
    setError(null)
    void bridge
      .providerStatus()
      .then((value) => {
        if (!alive || token !== generation.current) return
        setStatus(value)
        onStatus(value)
        if (!dirty.current) setEditor(value.config ?? emptyConfig)
      })
      .catch((cause: unknown) => {
        if (!alive || token !== generation.current) return
        setStatus(null)
        onStatus(null)
        setError(errorCode(cause))
      })
      .finally(() => {
        if (alive && token === generation.current) setPending(false)
      })
    return () => {
      alive = false
    }
  }, [bridge, open, onStatus])
  useEffect(
    () => () => {
      generation.current++
    },
    [],
  )

  const customValid = editor.preset !== 'custom' || validCustom(editor.custom)
  const targetId = `${editor.preset}-${editor.custom?.baseUrl || ''}`
  async function update(action: 'save' | 'clear' | 'refresh') {
    if (locked.current || pending || credentialBusy || modelsBusy) return
    if (action === 'save' && (!validModel(editor.model) || !customValid)) return
    locked.current = true
    const token = ++generation.current
    setPending(true)
    setError(null)
    setNotice(null)
    try {
      if (action === 'save') await bridge.setProviderConfig({ ...editor })
      if (action === 'clear') await bridge.clearProviderConfig()
      // Invalidate stale readiness immediately, including an uncertain write/readback failure.
      if (token !== generation.current) return
      setStatus(null)
      onStatus(null)
      const value = await bridge.providerStatus()
      if (token !== generation.current) return
      setStatus(value)
      onStatus(value)
      if (action !== 'refresh' || !dirty.current) {
        setEditor(value.config ?? emptyConfig)
        dirty.current = false
        setDirtyView(false)
      }
      if (action !== 'refresh') setNotice(action === 'save' ? 'saved' : 'cleared')
    } catch (cause) {
      if (token === generation.current) {
        setStatus(null)
        onStatus(null)
        setError(errorCode(cause))
      }
    } finally {
      locked.current = false
      if (token === generation.current) setPending(false)
    }
  }
  const sections = [
    { id: 'shell' as const, title: t.shellSettings, intro: t.shellIntro, Icon: SlidersHorizontal },
    { id: 'general' as const, title: t.generalSettings, intro: t.generalIntro, Icon: Settings2 },
    {
      id: 'provider' as const,
      title: t.providerSettings,
      intro: t.providerIntro,
      Icon: SlidersHorizontal,
    },
    {
      id: 'connection' as const,
      title: t.connectionSettings,
      intro: t.connectionIntro,
      Icon: LockKeyhole,
    },
    {
      id: 'permissions' as const,
      title: t.permissionsSettings,
      intro: t.permissionsIntro,
      Icon: ShieldCheck,
    },
    { id: 'about' as const, title: t.aboutSettings, intro: t.aboutIntro, Icon: Info },
  ]
  const current = sections.find((item) => item.id === section)!
  const visible = sections.filter((item) =>
    item.title.toLocaleLowerCase(locale).includes(search.toLocaleLowerCase(locale)),
  )
  return (
    <div className="settings-layout">
      <aside className="settings-navigation" aria-label={t.settingsSections}>
        <label className="settings-search">
          <Search size={14} />
          <input
            type="search"
            aria-label={t.findSettings}
            placeholder={t.findSettings}
            value={search}
            onChange={(event) => setSearch(event.target.value)}
          />
        </label>
        <div className="settings-section-links">
          {visible.map(({ id, title, Icon }) => (
            <button
              key={id}
              aria-current={id === section ? 'page' : undefined}
              onClick={() => onSection(id)}
            >
              <Icon size={15} />
              {title}
            </button>
          ))}
          {!visible.length && <p>{t.settingsNoMatches}</p>}
        </div>
        <span className="settings-local-label">
          <LockKeyhole size={12} />
          {t.local}
        </span>
      </aside>
      <div className="settings-detail" aria-busy={pending}>
        <div className="settings-detail-heading">
          <h3>{current.title}</h3>
          <p>{current.intro}</p>
        </div>
        <ShellSettingsPanel bridge={bridge} locale={locale} active={open && section === 'shell'} />
        {section === 'permissions' && (
          <PermissionsSection
            bridge={bridge}
            locale={locale}
            projectId={projectId}
            active={open && section === 'permissions'}
          />
        )}
        {section === 'general' && (
          <>
            <section className="settings-section" aria-labelledby="appearance-title">
              <h4 id="appearance-title">{t.interfacePreferences}</h4>
              <label className="settings-language settings-row">
                <span>
                  <Globe2 size={16} />
                  {t.language}
                </span>
                <select
                  aria-label={t.language}
                  value={locale}
                  disabled={localeBusy || bridge.environment === 'unavailable'}
                  onChange={(event) => onLocale(event.target.value as Locale)}
                >
                  <option value="id">Bahasa Indonesia</option>
                  <option value="en">English</option>
                </select>
              </label>
              <p>{t.languageNote}</p>
              <label className="settings-language settings-row">
                <span>
                  <Gauge size={16} />
                  {t.speedLabel}
                </span>
                <select
                  aria-label={t.speedLabel}
                  value={motion}
                  onChange={(event) => {
                    const value = event.target.value as MotionSpeed
                    applyMotion(value)
                    setMotion(value)
                  }}
                >
                  <option value="fast">{t.speedFast}</option>
                  <option value="normal">{t.speedNormal}</option>
                  <option value="slow">{t.speedSlow}</option>
                  <option value="off">{t.speedOff}</option>
                </select>
              </label>
              <p>{t.speedNote}</p>
            </section>
            <section className="settings-section">
              <h4>{t.notifyTitle}</h4>
              <p>{t.notifyNote}</p>
              <label className="settings-language settings-row">
                <span>
                  <Bell size={16} />
                  {t.notifyToggle}
                </span>
                <input
                  type="checkbox"
                  role="switch"
                  checked={notifyOn}
                  onChange={(event) => {
                    setNotifyOn(event.target.checked)
                    setNotificationsEnabled(event.target.checked)
                  }}
                />
              </label>
            </section>
            <section className="settings-section">
              <h4>{t.readOnlyPolicy}</h4>
              <p>{t.readOnlyPolicyNote}</p>
            </section>
            <section className="settings-section">
              <h4>{t.storageLocation}</h4>
              <p>{t.storageNote}</p>
            </section>
          </>
        )}
        {section === 'provider' && (
          <>
            <div className="settings-state">
              <span className="status-dot" />
              {t.metadataOnly}
            </div>
            <div className="provider-form">
              <label>
                {t.providerPreset}
                <select
                  value={editor.preset}
                  disabled={
                    pending || credentialBusy || modelsBusy || bridge.environment === 'unavailable'
                  }
                  onChange={(event) =>
                    edit({
                      preset: event.target.value as ProviderPreset,
                      model: '',
                      ...(event.target.value === 'custom'
                        ? { custom: { name: '', baseUrl: '' } }
                        : {}),
                    })
                  }
                >
                  {PROVIDERS.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.label}
                    </option>
                  ))}
                </select>
              </label>
            </div>
            {editor.preset === 'custom' ? (
              <div className="provider-form">
                <label>
                  {locale === 'id' ? 'Nama provider' : 'Provider name'}
                  <input
                    value={editor.custom?.name || ''}
                    maxLength={60}
                    autoComplete="off"
                    disabled={pending || credentialBusy || modelsBusy}
                    onChange={(e) =>
                      edit({
                        ...editor,
                        custom: { name: e.target.value, baseUrl: editor.custom?.baseUrl || '' },
                      })
                    }
                  />
                </label>
                <label>
                  Base URL
                  <input
                    value={editor.custom?.baseUrl || ''}
                    maxLength={512}
                    placeholder="https://api.example.com/v1"
                    spellCheck={false}
                    autoComplete="off"
                    disabled={pending || credentialBusy || modelsBusy}
                    onChange={(e) =>
                      edit({
                        ...editor,
                        custom: { name: editor.custom?.name || '', baseUrl: e.target.value },
                      })
                    }
                  />
                </label>
                <p>
                  {locale === 'id'
                    ? 'OpenAI-compatible saja. HTTPS publik; tanpa URL lokal, query, atau kredensial. API key terikat ke Base URL ini.'
                    : 'OpenAI-compatible only. Public HTTPS; no local URLs, queries, or credentials. The API key is bound to this Base URL.'}
                </p>
              </div>
            ) : (
              <p className="settings-save-state">{providerBase(editor.preset)}</p>
            )}
            <CredentialControls
              key={`${targetId}-${open}`}
              bridge={bridge}
              open={open}
              disabled={pending || modelsBusy || !customValid}
              locale={locale}
              preset={editor.preset}
              custom={editor.custom}
              onInvalidate={invalidateCredential}
              onBusy={setCredentialBusy}
            />
            <ModelCatalog
              key={`models-${targetId}-${open}-${modelRevision}`}
              bridge={bridge}
              preset={editor.preset}
              custom={editor.custom}
              selectedModel={editor.model}
              locale={locale}
              disabled={pending || credentialBusy || !open || !customValid}
              onSelect={(model) => edit({ ...editor, model })}
              onBusy={setModelsBusy}
            />
            <form
              className="provider-form"
              onSubmit={(event) => {
                event.preventDefault()
                void update('save')
              }}
            >
              <label>
                {t.modelId}
                <input
                  value={editor.model}
                  maxLength={128}
                  spellCheck={false}
                  autoComplete="off"
                  autoCapitalize="off"
                  aria-describedby="model-hint model-validation"
                  aria-invalid={editor.model !== '' && !validModel(editor.model)}
                  disabled={
                    pending || credentialBusy || modelsBusy || bridge.environment === 'unavailable'
                  }
                  onChange={(event) => edit({ ...editor, model: event.target.value })}
                />
              </label>
              <p id="model-hint">{t.modelHint}</p>
              <p id="model-validation" className="settings-error">
                {editor.model && !validModel(editor.model) ? t.modelInvalid : null}
              </p>
              <span className="settings-save-state">
                {dirtyView
                  ? t.unsavedConfig
                  : status
                    ? status.config
                      ? t.savedConfig
                      : t.noConfig
                    : t.statusUnknown}
              </span>
              <div className="settings-actions">
                <button
                  className="primary-button"
                  disabled={
                    pending ||
                    credentialBusy ||
                    modelsBusy ||
                    !validModel(editor.model) ||
                    !customValid ||
                    bridge.environment === 'unavailable'
                  }
                >
                  {pending ? t.loading : t.saveConfig}
                </button>
                <button
                  className="secondary-button"
                  type="button"
                  disabled={pending || credentialBusy || modelsBusy || !dirtyView || !status}
                  onClick={() => {
                    setEditor(status?.config ?? emptyConfig)
                    dirty.current = false
                    setDirtyView(false)
                    setNotice(null)
                  }}
                >
                  {t.resetEdits}
                </button>
                <button
                  className="text-action"
                  type="button"
                  disabled={
                    pending ||
                    credentialBusy ||
                    modelsBusy ||
                    !status?.config ||
                    bridge.environment === 'unavailable'
                  }
                  onClick={() => void update('clear')}
                >
                  {t.clearConfig}
                </button>
              </div>
            </form>
            <section className="settings-section">
              <h4>{t.fixedOrigin}</h4>
              <code>{providerBase(editor.preset, editor.custom)}</code>
              <p>{t.fixedOriginNote}</p>
            </section>
          </>
        )}
        {section === 'connection' && (
          <>
            <section className="settings-section settings-status-card">
              <h4>{t.backendStatus}</h4>
              <strong>
                {!status
                  ? t.statusUnknown
                  : status.closed
                    ? t.backendClosed
                    : status.blocked
                      ? t.backendBlocked
                      : status.liveEnabled
                        ? t.backendPolicyEnabled
                        : t.backendDisabled}
              </strong>
              {status && (
                <dl>
                  <div>
                    <dt>{t.recoveredTurns}</dt>
                    <dd>{status.recoveredTurns}</dd>
                  </div>
                  <div>
                    <dt>{t.pendingTickets}</dt>
                    <dd>{status.pendingTickets}</dd>
                  </div>
                </dl>
              )}
            </section>
            <section className="settings-section">
              <h4>{t.credentialGate}</h4>
              <p>{t.credentialGateNote}</p>
            </section>
            <section className="settings-section">
              <h4>{t.readOnlyPolicy}</h4>
              <p>{t.readOnlyPolicyNote}</p>
            </section>
          </>
        )}
        {section === 'about' && (
          <>
            <div className="settings-about-brand">
              <span className="brand-mark" aria-hidden="true" />
              <strong>TRULEK</strong>
            </div>
            <p>{t.aboutVersion}</p>
            <p>{t.aboutStack}</p>
            <section className="settings-section">
              <h4>{t.local}</h4>
              <p>{t.aboutPrivacy}</p>
            </section>
          </>
        )}
        {error && (
          <p className="settings-error" role="alert">
            {t[`error_${error}`]}
          </p>
        )}
        {notice && (
          <p className="settings-success" role="status">
            {notice === 'saved' ? t.configSaved : t.configCleared}
          </p>
        )}
        {(section === 'provider' || section === 'connection' || error) && (
          <button
            className="text-action settings-refresh"
            disabled={
              pending || credentialBusy || modelsBusy || bridge.environment === 'unavailable'
            }
            onClick={() => void update('refresh')}
          >
            {t.refreshStatus}
          </button>
        )}
      </div>
    </div>
  )
}
