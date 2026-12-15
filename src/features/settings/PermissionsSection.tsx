import { useEffect, useRef, useState } from 'react'
import { messages } from '../../i18n/messages'
import {
  errorCode,
  type CommandRule,
  type CommandRuleSet,
  type ErrorCode,
  type Locale,
  type WorkspaceBridge,
} from '../../lib/contracts'

function validRules(value: unknown): value is CommandRuleSet {
  return (
    !!value &&
    Array.isArray((value as CommandRuleSet).rules) &&
    (value as CommandRuleSet).rules.every(
      (rule) =>
        rule &&
        typeof rule.id === 'string' &&
        (rule.action === 'command' || rule.action === 'write') &&
        typeof rule.pattern === 'string' &&
        (rule.decision === 'allow' || rule.decision === 'ask' || rule.decision === 'deny'),
    )
  )
}

function RuleList({
  bridge,
  locale,
  scope,
  title,
  active,
}: {
  bridge: WorkspaceBridge
  locale: Locale
  scope: string | null
  title: string
  active: boolean
}) {
  const t = messages[locale]
  const [rules, setRules] = useState<CommandRule[]>([])
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<ErrorCode | null>(null)
  const [pattern, setPattern] = useState('')
  const [action, setAction] = useState<'command' | 'write'>('command')
  const [decision, setDecision] = useState<'allow' | 'ask' | 'deny'>('ask')
  const generation = useRef(0)
  useEffect(() => {
    const token = ++generation.current
    if (!active || !bridge.commandRules) return
    void Promise.resolve().then(async () => {
      if (token !== generation.current) return
      setBusy(true)
      setError(null)
      try {
        const value = await bridge.commandRules!(scope)
        if (token !== generation.current) return
        if (!validRules(value)) throw { code: 'invalid_state' }
        setRules(value.rules)
      } catch (cause) {
        if (token === generation.current) setError(errorCode(cause))
      } finally {
        if (token === generation.current) setBusy(false)
      }
    })
  }, [active, bridge, scope])
  async function save(next: CommandRule[]) {
    if (busy || !bridge.saveCommandRules) return
    setBusy(true)
    setError(null)
    try {
      await bridge.saveCommandRules(scope, { rules: next })
      setRules(next)
    } catch (cause) {
      setError(errorCode(cause))
    } finally {
      setBusy(false)
    }
  }
  function add() {
    const trimmed = pattern.trim()
    if (!trimmed) return
    setPattern('')
    void save([...rules, { id: `rule-${Date.now()}`, action, pattern: trimmed, decision }])
  }
  return (
    <section className="settings-section" aria-label={title}>
      <h4>{title}</h4>
      {busy && <p role="status">{t.loading}</p>}
      {error && <p role="alert">{t[`error_${error}`]}</p>}
      {!busy && !rules.length && <p>{t.permissionsEmpty}</p>}
      <ul className="activity-list" aria-label={title}>
        {rules.map((rule) => (
          <li key={rule.id}>
            <span>{rule.action}</span>
            <span>{rule.pattern}</span>
            <span>{rule.decision}</span>
            <button
              className="text-action"
              disabled={busy}
              onClick={() => void save(rules.filter((item) => item.id !== rule.id))}
            >
              {t.permissionsDelete}
            </button>
          </li>
        ))}
      </ul>
      <div className="demo-tool-actions">
        <input
          type="text"
          aria-label={t.permissionsPattern}
          placeholder={t.permissionsPattern}
          value={pattern}
          onChange={(event) => setPattern(event.target.value)}
        />
        <select
          aria-label={t.permissionsAction}
          value={action}
          onChange={(event) => setAction(event.target.value as 'command' | 'write')}
        >
          <option value="command">{t.permissionsActionCommand}</option>
          <option value="write">{t.permissionsActionWrite}</option>
        </select>
        <select
          aria-label={t.permissionsDecision}
          value={decision}
          onChange={(event) => setDecision(event.target.value as 'allow' | 'ask' | 'deny')}
        >
          <option value="allow">{t.permissionsAllow}</option>
          <option value="ask">{t.permissionsAsk}</option>
          <option value="deny">{t.permissionsDeny}</option>
        </select>
        <button className="primary-button" disabled={busy || !pattern.trim()} onClick={add}>
          {t.permissionsAdd}
        </button>
      </div>
    </section>
  )
}

export function PermissionsSection({
  bridge,
  locale,
  projectId,
  active,
}: {
  bridge: WorkspaceBridge
  locale: Locale
  projectId: string | null
  active: boolean
}) {
  const t = messages[locale]
  return (
    <>
      <p>{t.permissionsIntro}</p>
      <RuleList
        bridge={bridge}
        locale={locale}
        scope={null}
        title={t.permissionsGlobal}
        active={active}
      />
      <RuleList
        bridge={bridge}
        locale={locale}
        scope={projectId}
        title={t.permissionsProject}
        active={active && !!projectId}
      />
    </>
  )
}
