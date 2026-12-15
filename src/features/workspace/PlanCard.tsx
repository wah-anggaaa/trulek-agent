import { useState } from 'react'
import { messages } from '../../i18n/messages'
import {
  errorCode,
  type ErrorCode,
  type Locale,
  type TurnPlan,
  type TurnTicket,
  type WorkspaceBridge,
} from '../../lib/contracts'

export function PlanCard({
  bridge,
  ticket,
  initial,
  ready,
  locale,
}: {
  bridge: WorkspaceBridge
  ticket: TurnTicket
  initial: TurnPlan
  ready: boolean
  locale: Locale
}) {
  const t = messages[locale]
  const [plan, setPlan] = useState<TurnPlan>(initial)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<ErrorCode | null>(null)
  const decided = plan.status !== 'proposed'
  async function approve() {
    if (busy || decided || !ready || !bridge.decidePlan) return
    setBusy(true)
    setError(null)
    try {
      const next = await bridge.decidePlan(ticket, true)
      setPlan(next)
    } catch (cause) {
      setError(errorCode(cause))
    } finally {
      setBusy(false)
    }
  }
  return (
    <section className="demo-tool-card" aria-label={t.planTitle}>
      <h2>{t.planTitle}</h2>
      <ol className="plan-checklist">
        {plan.steps.map((step) => (
          <li key={step.id} data-state={step.state}>
            <input
              type="checkbox"
              checked={step.state === 'done'}
              disabled
              aria-label={step.text}
            />
            <span>{step.text}</span>
            {step.path && <code>{step.path}</code>}
          </li>
        ))}
      </ol>
      {busy && <p role="status">{t.loading}</p>}
      {error && <p role="alert">{t[`error_${error}`]}</p>}
      {decided && <p role="status">{t.planDecided}</p>}
      <div className="demo-tool-actions">
        <button
          className="primary-button"
          disabled={busy || decided || !ready || !bridge.decidePlan}
          onClick={() => void approve()}
        >
          {t.planApprove}
        </button>
      </div>
    </section>
  )
}
