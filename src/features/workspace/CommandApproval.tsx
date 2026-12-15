import { useEffect, useRef, useState } from 'react'
import { messages } from '../../i18n/messages'
import {
  errorCode,
  type CommandRule,
  type ErrorCode,
  type Locale,
  type PendingCommand,
  type WorkspaceBridge,
} from '../../lib/contracts'
import { notify } from '../../lib/notify'

function validPending(rows: unknown): rows is PendingCommand[] {
  return (
    Array.isArray(rows) &&
    rows.every(
      (row) =>
        row &&
        typeof row.id === 'string' &&
        typeof row.terminalId === 'string' &&
        typeof row.command === 'string' &&
        (row.ruleId === null || typeof row.ruleId === 'string'),
    )
  )
}

/// Polls the backend command gate and decides pending approvals. Deciding
/// forwards Enter (allow) or Ctrl-C (deny); "remember" appends a project rule
/// so the same command resolves without a dialog next time.
function useCommandApprovals(bridge: WorkspaceBridge, projectId: string | null) {
  const [pending, setPending] = useState<PendingCommand[]>([])
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<ErrorCode | null>(null)
  const deciding = useRef(false)
  useEffect(() => {
    if (!bridge.commandPending) return
    let alive = true
    const tick = () => {
      void bridge.commandPending!()
        .then((rows) => {
          if (alive && validPending(rows)) setPending(rows)
        })
        .catch(() => {
          // A transient poll failure must not disturb the session.
        })
    }
    tick()
    const timer = window.setInterval(tick, 1000)
    return () => {
      alive = false
      window.clearInterval(timer)
    }
  }, [bridge])
  async function decide(requestId: string, approve: boolean, remember: boolean) {
    if (deciding.current || busy || !bridge.commandDecide) return
    deciding.current = true
    setBusy(true)
    setError(null)
    try {
      const entry = pending.find((item) => item.id === requestId)
      await bridge.commandDecide(requestId, approve)
      if (remember && projectId && entry && bridge.commandRules && bridge.saveCommandRules) {
        const current = await bridge.commandRules(projectId)
        const rule: CommandRule = {
          id: `rule-${Date.now()}`,
          action: 'command',
          pattern: entry.command,
          decision: approve ? 'allow' : 'deny',
        }
        await bridge.saveCommandRules(projectId, { rules: [...current.rules, rule] })
      }
      setPending((rows) => rows.filter((row) => row.id !== requestId))
    } catch (cause) {
      setError(errorCode(cause))
    } finally {
      deciding.current = false
      setBusy(false)
    }
  }
  return { pending, busy, error, decide }
}

export function CommandApproval({
  bridge,
  locale,
  projectId,
}: {
  bridge: WorkspaceBridge
  locale: Locale
  projectId: string | null
}) {
  const t = messages[locale]
  const { pending, busy, error, decide } = useCommandApprovals(bridge, projectId)
  const [remember, setRemember] = useState(false)
  const notified = useRef(new Set<string>())
  useEffect(() => {
    for (const row of pending) {
      if (!notified.current.has(row.id)) {
        notified.current.add(row.id)
        notify(t.notifyApproval, row.command.slice(0, 120))
      }
    }
  }, [pending, t])
  if (!pending.length) return null
  return (
    <div
      className="command-approval-overlay"
      role="dialog"
      aria-modal="true"
      aria-label={t.commandApprovalTitle}
    >
      {pending.map((item) => (
        <div
          key={item.id}
          className="demo-tool-card"
          role="group"
          aria-label={t.commandApprovalTitle}
        >
          <strong>{item.command}</strong>
          <p>{t.commandApprovalHint}</p>
          <label>
            <input
              type="checkbox"
              checked={remember}
              disabled={!projectId}
              onChange={(event) => setRemember(event.target.checked)}
            />{' '}
            {t.commandRemember}
          </label>
          {error && <p role="alert">{t[`error_${error}`]}</p>}
          <div className="demo-tool-actions">
            <button
              className="secondary-button"
              disabled={busy}
              onClick={() => void decide(item.id, false, remember)}
            >
              {t.commandDeny}
            </button>
            <button
              className="primary-button"
              disabled={busy}
              onClick={() => void decide(item.id, true, remember)}
            >
              {t.commandAllow}
            </button>
          </div>
        </div>
      ))}
    </div>
  )
}
