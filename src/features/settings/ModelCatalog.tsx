import { useEffect, useRef, useState } from 'react'
import { messages } from '../../i18n/messages'
import {
  errorCode,
  validModel,
  type ErrorCode,
  type CustomProviderConfig,
  type Locale,
  type ProviderPreset,
  type WorkspaceBridge,
} from '../../lib/contracts'

type Props = {
  bridge: WorkspaceBridge
  custom?: CustomProviderConfig
  preset: ProviderPreset
  selectedModel: string
  locale: Locale
  disabled: boolean
  onSelect: (model: string) => void
  onBusy: (busy: boolean) => void
}
// Mounted per provider/open/key generation. Never request the provider on mount.
export function ModelCatalog({
  bridge,
  preset,
  custom,
  selectedModel,
  locale,
  disabled,
  onSelect,
  onBusy,
}: Props) {
  const t = messages[locale]
  const alive = useRef(false)
  const locked = useRef(false)
  const [supported, setSupported] = useState(false)
  const [busy, setBusy] = useState(false)
  const [models, setModels] = useState<string[] | null>(null)
  const [error, setError] = useState<ErrorCode | null>(null)
  useEffect(() => {
    let current = true
    alive.current = true
    void bridge
      .credentialPolicy()
      .then((p) => {
        if (current)
          setSupported(
            bridge.environment === 'native' &&
              p.enabled &&
              (p.backend === 'windows_credential_manager' || p.backend === 'linux_secret_service'),
          )
      })
      .catch(() => {})
    return () => {
      current = false
      alive.current = false
      onBusy(false)
    }
  }, [bridge, onBusy])
  async function fetchModels() {
    if (locked.current || disabled || !supported) return
    locked.current = true
    setBusy(true)
    onBusy(true)
    setModels(null)
    setError(null)
    try {
      const policy = await bridge.credentialPolicy()
      if (!alive.current) return
      if (!policy.enabled || policy.backend !== 'windows_credential_manager')
        throw { code: 'credential_unavailable' }
      const rows = await (custom ? bridge.fetchModels(preset, custom) : bridge.fetchModels(preset))
      if (!alive.current) return
      if (
        !Array.isArray(rows) ||
        rows.length > 4096 ||
        rows.some((id) => typeof id !== 'string' || !validModel(id))
      )
        throw { code: 'provider_protocol' }
      setModels([...new Set(rows)].sort())
    } catch (cause) {
      if (alive.current) setError(errorCode(cause))
    } finally {
      locked.current = false
      if (alive.current) {
        setBusy(false)
        onBusy(false)
      }
    }
  }
  return (
    <section
      className="settings-section model-catalog"
      aria-busy={busy}
      aria-label={t.modelCatalog}
    >
      <div className="settings-actions">
        <button
          type="button"
          className="secondary-button"
          disabled={disabled || busy || !supported}
          onClick={() => void fetchModels()}
        >
          {busy ? t.fetchingModels : t.fetchModels}
        </button>
      </div>
      <p>{supported ? t.fetchModelsHint : t.fetchModelsUnavailable}</p>
      {models !== null && (
        <>
          <p role="status">{models.length ? t.modelsFetched : t.modelsEmpty}</p>
          {!!models.length && (
            <label>
              {t.availableModels}
              <select
                aria-label={t.availableModels}
                value={models.includes(selectedModel) ? selectedModel : ''}
                disabled={disabled || busy}
                onChange={(e) => {
                  if (e.target.value) onSelect(e.target.value)
                }}
              >
                <option value="">{t.chooseModel}</option>
                {models.map((id) => (
                  <option key={id} value={id}>
                    {id}
                  </option>
                ))}
              </select>
            </label>
          )}
        </>
      )}
      {error && (
        <p className="settings-error" role="alert">
          {t[`error_${error}`]}
        </p>
      )}
    </section>
  )
}
