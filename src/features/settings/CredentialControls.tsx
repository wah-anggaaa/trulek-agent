import { useEffect, useRef, useState } from 'react'
import { messages } from '../../i18n/messages'
import {
  errorCode,
  validCredential,
  providerLabel,
  type CustomProviderConfig,
  type CredentialPolicy,
  type ErrorCode,
  type Locale,
  type ProviderPreset,
  type WorkspaceBridge,
} from '../../lib/contracts'

type Props = {
  bridge: WorkspaceBridge
  open: boolean
  disabled: boolean
  locale: Locale
  custom?: CustomProviderConfig
  preset: ProviderPreset
  onInvalidate: () => void
  onBusy: (busy: boolean) => void
}
// Intentionally uncontrolled: no key in React state, browser storage or readback.
// JS/webview/IPC copies cannot be reliably zeroized; clearing is best effort only.
export function CredentialControls({
  bridge,
  open,
  disabled,
  locale,
  preset,
  custom,
  onInvalidate,
  onBusy,
}: Props) {
  const t = messages[locale]
  const input = useRef<HTMLInputElement>(null)
  const mounted = useRef(false)
  const locked = useRef(false)
  const generation = useRef(0)
  const [policy, setPolicy] = useState<CredentialPolicy | null>(null)
  const [pending, setPending] = useState(open)
  const [valid, setValid] = useState(false)
  const [hasInput, setHasInput] = useState(false)
  const [confirming, setConfirming] = useState(false)
  const [error, setError] = useState<ErrorCode | null>(null)
  const [notice, setNotice] = useState<'written' | 'deleted' | null>(null)
  const supported = (p: CredentialPolicy | null) =>
    bridge.environment === 'native' &&
    p?.enabled === true &&
    (p.backend === 'windows_credential_manager' || p.backend === 'linux_secret_service') &&
    Number.isInteger(p.maxBytes) &&
    p.maxBytes > 0 &&
    p.maxBytes <= 2560
  function clearInput() {
    if (input.current) input.current.value = ''
    setValid(false)
    setHasInput(false)
  }
  useEffect(() => {
    mounted.current = true
    const field = input.current
    const counter = generation
    const token = ++counter.current
    if (field) field.value = ''
    if (open) {
      void bridge
        .credentialPolicy()
        .then((value) => {
          if (mounted.current && token === generation.current) setPolicy(value)
        })
        .catch((cause: unknown) => {
          if (mounted.current && token === generation.current) setError(errorCode(cause))
        })
        .finally(() => {
          if (mounted.current && token === generation.current) setPending(false)
        })
    }
    return () => {
      mounted.current = false
      counter.current = token + 1
      if (field) field.value = ''
      onBusy(false)
    }
  }, [bridge, open, onBusy])

  async function mutate(action: 'replace' | 'delete') {
    if (locked.current || pending || disabled || !supported(policy)) return
    if (action === 'replace' && !valid) return
    locked.current = true
    const token = generation.current
    const current = () => mounted.current && token === generation.current
    setPending(true)
    onBusy(true)
    setError(null)
    setNotice(null)
    try {
      // Fresh capability read, no secret read. A displayed policy is not authorization.
      const actual = await bridge.credentialPolicy()
      if (!current()) return
      setPolicy(actual)
      if (!supported(actual)) throw { code: 'credential_unavailable' }
      let request: Promise<void>
      if (action === 'replace') {
        let key = input.current?.value ?? ''
        clearInput()
        try {
          if (!validCredential(key, actual.maxBytes)) throw { code: 'credential_invalid' }
          onInvalidate()
          request = custom
            ? bridge.replaceProviderKey(preset, key, custom)
            : bridge.replaceProviderKey(preset, key)
        } finally {
          key = ''
        }
      } else {
        clearInput()
        onInvalidate()
        request = custom
          ? bridge.deleteProviderKey(preset, custom)
          : bridge.deleteProviderKey(preset)
      }
      await request
      if (current()) {
        setNotice(action === 'replace' ? 'written' : 'deleted')
        setConfirming(false)
      }
    } catch (cause) {
      if (current()) {
        clearInput()
        setError(errorCode(cause))
      }
    } finally {
      locked.current = false
      if (current()) {
        setPending(false)
        onBusy(false)
      }
    }
  }
  return (
    <section
      className="settings-section credential-controls"
      aria-labelledby="credential-title"
      aria-busy={pending}
    >
      <h4 id="credential-title">
        {t.credentialTitle} · {providerLabel(preset, custom)}
      </h4>
      <p>
        {supported(policy)
          ? t.credentialPrivacy
          : policy?.backend === 'linux_review_required'
            ? t.credentialLinux
            : t.credentialUnsupported}
      </p>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          void mutate('replace')
        }}
      >
        <label htmlFor="provider-key">{t.credentialKey}</label>
        <input
          id="provider-key"
          ref={input}
          type="password"
          maxLength={2560}
          autoComplete="new-password"
          spellCheck={false}
          autoCapitalize="off"
          aria-describedby="credential-hint"
          disabled={!open || disabled || pending || !supported(policy)}
          onChange={(e) => {
            setHasInput(e.target.value.length > 0)
            setValid(validCredential(e.target.value, policy?.maxBytes))
            setNotice(null)
            setConfirming(false)
          }}
        />
        <p id="credential-hint">{t.credentialHint}</p>
        <div className="settings-actions">
          <button
            className="primary-button"
            disabled={!open || disabled || pending || !supported(policy) || !valid}
          >
            {t.credentialSave}
          </button>
          <button
            type="button"
            className="text-action"
            disabled={pending || !hasInput}
            onClick={clearInput}
          >
            {t.credentialDiscard}
          </button>
          <button
            type="button"
            className="text-action"
            disabled={disabled || pending || !supported(policy)}
            onClick={() => {
              clearInput()
              setConfirming(true)
              setNotice(null)
            }}
          >
            {t.credentialDelete}
          </button>
        </div>
      </form>
      {confirming && (
        <div className="credential-confirm">
          <p>
            {t.credentialDeleteConfirm}
            {custom ? ` ${custom.baseUrl}` : ''}
          </p>
          <div className="settings-actions">
            <button
              className="secondary-button"
              disabled={pending || disabled}
              onClick={() => void mutate('delete')}
            >
              {t.credentialConfirmDelete}
            </button>
            <button className="text-action" disabled={pending} onClick={() => setConfirming(false)}>
              {t.cancel}
            </button>
          </div>
        </div>
      )}
      {notice && (
        <p role="status">{notice === 'written' ? t.credentialWritten : t.credentialDeleted}</p>
      )}
      {error && (
        <div role="alert" className="settings-error">
          <p>{t[`error_${error}`]}</p>
          <p>{t.credentialUncertain}</p>
        </div>
      )}
    </section>
  )
}
