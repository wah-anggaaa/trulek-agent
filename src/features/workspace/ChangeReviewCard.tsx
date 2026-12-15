import { useEffect, useRef, useState } from 'react'
import { messages } from '../../i18n/messages'
import {
  errorCode,
  validChangeReview,
  validChangePreflight,
  validApplyRequest,
  validApplyResult,
  type ApplyRequest,
  type ChangeReview,
  type ErrorCode,
  type Locale,
  type TurnTicket,
  type WorkspaceBridge,
} from '../../lib/contracts'

type Props = {
  bridge: WorkspaceBridge
  ticket: TurnTicket
  locale: Locale
  initial?: ChangeReview
  ready?: boolean
}
export function ChangeReviewCard(props: Props) {
  return <ReviewCard key={`${props.ticket.sessionId}:${props.ticket.turnId}`} {...props} />
}
function ReviewCard({ bridge, ticket, locale, initial, ready = true }: Props) {
  const t = messages[locale]
  const [value, setValue] = useState<ChangeReview | null>(
    initial && validChangeReview(initial, ticket) ? initial : null,
  )
  const [loaded, setLoaded] = useState(!!initial)
  const [busy, setBusy] = useState(false)
  const [uncertain, setUncertain] = useState(false)
  const [checked, setChecked] = useState(false)
  const [applyRequest, setApplyRequest] = useState<ApplyRequest | null>(null)
  const [applied, setApplied] = useState(false)
  const [applyDenied, setApplyDenied] = useState(false)
  const [applyUncertain, setApplyUncertain] = useState(false)
  const [error, setError] = useState<ErrorCode | null>(null)
  const lock = useRef(false)
  const alive = useRef(false)
  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
    }
  }, [])
  if (bridge.environment !== 'native' || !bridge.getChangeReview || !bridge.decideChangeReview)
    return null

  async function load() {
    if (lock.current) return
    lock.current = true
    setBusy(true)
    setError(null)
    setChecked(false)
    try {
      const result = await bridge.getChangeReview!(ticket)
      if (result !== null && !validChangeReview(result, ticket)) throw { code: 'invalid_state' }
      if (alive.current) {
        setValue(result)
        setLoaded(true)
        setUncertain(false)
      }
    } catch (cause) {
      if (alive.current) setError(errorCode(cause))
    } finally {
      lock.current = false
      if (alive.current) setBusy(false)
    }
  }
  async function decide(accept: boolean) {
    if (!value || value.status !== 'pending' || uncertain || lock.current || !ready) return
    lock.current = true
    setBusy(true)
    setError(null)
    setChecked(false)
    try {
      const result = await bridge.decideChangeReview!(ticket, value.proposalId, accept)
      if (
        !validChangeReview(result, ticket) ||
        result.proposalId !== value.proposalId ||
        result.status !== (accept ? 'accepted' : 'rejected')
      )
        throw { code: 'invalid_state' }
      if (alive.current) setValue(result)
    } catch (cause) {
      // A lost response can follow a consumed decision. Never optimistically
      // claim success or silently replay; require explicit readback first.
      if (alive.current) {
        setUncertain(true)
        setError(errorCode(cause))
      }
    } finally {
      lock.current = false
      if (alive.current) setBusy(false)
    }
  }
  async function preflight() {
    if (
      !value ||
      value.status !== 'accepted' ||
      lock.current ||
      !ready ||
      !bridge.preflightChangeReview
    )
      return
    lock.current = true
    setBusy(true)
    setError(null)
    setChecked(false)
    try {
      const result = await bridge.preflightChangeReview(ticket, value.proposalId)
      if (!validChangePreflight(result, value)) throw { code: 'invalid_state' }
      if (alive.current) setChecked(true)
    } catch (cause) {
      if (alive.current) setError(errorCode(cause))
    } finally {
      lock.current = false
      if (alive.current) setBusy(false)
    }
  }
  async function requestApply() {
    if (
      !value ||
      value.status !== 'accepted' ||
      !checked ||
      !ready ||
      lock.current ||
      !bridge.requestChangeApply
    )
      return
    lock.current = true
    setBusy(true)
    setError(null)
    try {
      const result = await bridge.requestChangeApply(ticket, value.proposalId)
      if (!validApplyRequest(result, value)) throw { code: 'invalid_state' }
      if (alive.current) setApplyRequest(result)
    } catch (cause) {
      if (alive.current) setError(errorCode(cause))
    } finally {
      lock.current = false
      if (alive.current) setBusy(false)
    }
  }
  async function decideApply(approve: boolean) {
    if (!applyRequest || lock.current || !ready || applyUncertain || !bridge.decideChangeApply)
      return
    lock.current = true
    setBusy(true)
    setError(null)
    try {
      const result = await bridge.decideChangeApply(applyRequest, approve)
      if (!validApplyResult(result, applyRequest) || result.applied !== approve)
        throw { code: 'invalid_state' }
      if (alive.current) {
        if (approve) setApplied(true)
        else setApplyDenied(true)
        setApplyRequest(null)
      }
    } catch (cause) {
      // A rule denial is definite: nothing was written. Any other failure may
      // have consumed the one-shot authorization before a lost reply — never
      // replay; ask the user to inspect the target and Git diff.
      if (alive.current) {
        if (errorCode(cause) === 'permission_denied') setApplyDenied(true)
        else setApplyUncertain(true)
        setError(errorCode(cause))
      }
    } finally {
      lock.current = false
      if (alive.current) setBusy(false)
    }
  }
  return (
    <section className="demo-tool-card" aria-label={t.changeReviewTitle}>
      <h3>{t.changeReviewTitle}</h3>
      <p>{t.changeReviewDisclosure}</p>
      <button className="secondary-button" disabled={busy || !ready} onClick={() => void load()}>
        {t.changeReviewLoad}
      </button>
      {loaded && !value && <p role="status">{t.changeReviewUnavailable}</p>}
      {value && (
        <>
          <strong>{value.path}</strong>
          <pre>{`--- before\n${value.before}\n+++ after\n${value.after}`}</pre>
          {value.status === 'pending' ? (
            <div className="demo-tool-actions">
              <button
                className="secondary-button"
                disabled={busy || uncertain || !ready}
                onClick={() => void decide(false)}
              >
                {t.changeReviewReject}
              </button>
              <button
                className="primary-button"
                disabled={busy || uncertain || !ready}
                onClick={() => void decide(true)}
              >
                {t.changeReviewAccept}
              </button>
            </div>
          ) : (
            <p role="status">
              {value.status === 'accepted' ? t.changeReviewAccepted : t.changeReviewRejected}
            </p>
          )}
        </>
      )}
      {value?.status === 'accepted' && bridge.preflightChangeReview && (
        <>
          <p>{t.changePreflightDisclosure}</p>
          <button
            className="secondary-button"
            disabled={busy || !ready}
            onClick={() => void preflight()}
          >
            {t.changePreflightCheck}
          </button>
          {checked && <p role="status">{t.changePreflightMatched}</p>}
        </>
      )}
      {value?.status === 'accepted' &&
        checked &&
        !applyRequest &&
        !applied &&
        !applyDenied &&
        !applyUncertain &&
        bridge.requestChangeApply && (
          <>
            <p>{t.applyRequestDisclosure}</p>
            <button
              className="secondary-button"
              disabled={busy || !ready}
              onClick={() => void requestApply()}
            >
              {t.applyRequestButton}
            </button>
          </>
        )}
      {applyRequest && !applied && !applyDenied && !applyUncertain && (
        <div className="demo-tool-actions">
          <button
            className="secondary-button"
            disabled={busy || !ready}
            onClick={() => void decideApply(false)}
          >
            {t.applyDeny}
          </button>
          <button
            className="primary-button"
            disabled={busy || !ready}
            onClick={() => void decideApply(true)}
          >
            {t.applyConfirm}: {applyRequest.path}
          </button>
        </div>
      )}
      {applied && <p role="status">{t.applySuccess}</p>}
      {applyDenied && <p role="status">{t.applyDenied}</p>}
      {applyUncertain && <p role="alert">{t.applyUncertain}</p>}
      {uncertain && <p role="status">{t.changeReviewUncertain}</p>}
      {error && <p role="alert">{t[`error_${error}`]}</p>}
    </section>
  )
}
