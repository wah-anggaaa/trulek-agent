import { useEffect, useRef, useState } from 'react'
import {
  allowsAttempt,
  errorCode,
  validInput,
  validChangeReview,
  validPlan,
  type ChangeReview,
  type Completion,
  type ReadApproval,
  type DemoDiff,
  type DemoApplyResult,
  type DemoCheckResult,
  type ErrorCode,
  type ReviewedProjectFile,
  type TurnPlan,
  type TurnTicket,
  type WorkspaceBridge,
} from '../../lib/contracts'

type Job = {
  ticket: TurnTicket
  input: string
  text: string
  sequence: number
  outcome: Completion | null
  acknowledged: boolean
  error: ErrorCode | null
  startedAt: number
  changeReview?: ChangeReview
  plan?: TurnPlan
  readApproval?: ReadApproval
  demoReadPath?: string
  demoDiff?: DemoDiff
}
const same = (a: TurnTicket, b: TurnTicket) => a.turnId === b.turnId && a.sessionId === b.sessionId
const fresh = (ticket: TurnTicket, input = ''): Job => ({
  ticket,
  input,
  text: '',
  sequence: 0,
  outcome: null,
  acknowledged: false,
  error: null,
  startedAt: Date.now(),
})

// One renderer admission at a time; backend still owns durable admission, deadlines,
// cancellation and completion. No renderer HTTP and no automatic prompt resend.
export function useChatTurn(bridge: WorkspaceBridge) {
  const demo = bridge.environment === 'fixture' && bridge.fileChatDemo === true
  const enabled = bridge.environment === 'native' || demo
  const [job, setJob] = useState<Job | null>(null)
  const [starting, setStarting] = useState(false)
  const [recovering, setRecovering] = useState(enabled)
  const [error, setError] = useState<ErrorCode | null>(null)
  const [stopError, setStopError] = useState<ErrorCode | null>(null)
  const [stopRequested, setStopRequested] = useState(false)
  const [stopping, setStopping] = useState(false)
  const [revision, setRevision] = useState(0)
  const [discovery, setDiscovery] = useState(0)
  const [deciding, setDeciding] = useState(false)
  const decisionLock = useRef(false)
  const decidedRead = useRef<string | null>(null)
  const [review, setReview] = useState<{
    turnId: string
    apply?: DemoApplyResult
    check?: DemoCheckResult
  } | null>(null)
  const [reviewBusy, setReviewBusy] = useState(false)
  const reviewLock = useRef(false)
  const admission = useRef(false)
  const alive = useRef(false)
  const lifetime = useRef(0)
  const latest = useRef(job)
  useEffect(() => {
    latest.current = job
  }, [job])
  useEffect(() => {
    alive.current = true
    const generation = ++lifetime.current
    return () => {
      alive.current = false
      lifetime.current = generation + 1
      const current = latest.current
      if (current && !current.outcome) void bridge.stopTurn(current.ticket).catch(() => {})
    }
  }, [bridge])

  useEffect(() => {
    if (!enabled) return
    let active = true
    void bridge
      .pendingTurns()
      .then((tickets) => {
        if (!active) return
        if (tickets.length > 4) throw { code: 'invalid_state' }
        if (tickets[0]) {
          setJob(fresh(tickets[0]))
          setStopping(false)
          setStopRequested(false)
          setStopError(null)
        }
        setRecovering(false)
      })
      .catch((cause: unknown) => {
        if (active) {
          setError(errorCode(cause))
          setRecovering(true)
        }
      })
    return () => {
      active = false
    }
  }, [bridge, discovery, enabled])

  const ticketId = job?.ticket.turnId
  useEffect(() => {
    const job = latest.current
    if (!job || job.acknowledged) return
    let active = true
    let timer: ReturnType<typeof setTimeout> | undefined
    const current: Job = { ...job, error: null }
    const publish = () => {
      if (active) {
        latest.current = { ...current }
        setJob(latest.current)
      }
    }
    async function poll() {
      try {
        if (!current.outcome) {
          const result = await bridge.pollTurn(current.ticket)
          if (!active) return
          if (bridge.environment === 'native') {
            if (result.changeReview && !validChangeReview(result.changeReview, current.ticket))
              throw { code: 'invalid_state' }
            current.changeReview = result.changeReview
            if (result.plan && !validPlan(result.plan, current.ticket))
              throw { code: 'invalid_state' }
            current.plan = result.plan

            const request = result.outcome ? undefined : result.readApproval
            if (
              request &&
              (typeof request.requestId !== 'string' ||
                !request.requestId ||
                typeof request.projectId !== 'string' ||
                !request.projectId ||
                !Array.isArray(request.paths) ||
                request.paths.length < 1 ||
                request.paths.length > 4 ||
                request.paths.some(
                  (path) => typeof path !== 'string' || !path || path.length > 4096,
                ) ||
                new Set(request.paths).size !== request.paths.length ||
                (request.reviewOnly && request.paths.length !== 1))
            )
              throw { code: 'invalid_state' }
            current.readApproval = request?.requestId === decidedRead.current ? undefined : request
          }
          if (demo) {
            current.demoReadPath = result.outcome ? undefined : result.demoReadPath
            current.demoDiff = result.demoDiff
          }
          if (result.events.length > 32) throw { code: 'invalid_state' }
          for (const event of result.events) {
            if (!same(event, current.ticket) || event.sequence <= current.sequence) continue
            current.sequence = event.sequence
            if (event.kind.type === 'text_delta') {
              const text = current.text + event.kind.text
              if (new TextEncoder().encode(text).length > 262_144) throw { code: 'output_limit' }
              current.text = text
            }
          }
          if (result.outcome) {
            if (!['finished', 'failed'].includes(result.outcome.status))
              throw { code: 'invalid_state' }
            if (result.outcome.status === 'finished') {
              const turn = result.outcome.turn
              if (
                turn.id !== current.ticket.turnId ||
                turn.sessionId !== current.ticket.sessionId ||
                !['completed', 'cancelled', 'failed', 'interrupted'].includes(turn.state) ||
                new TextEncoder().encode(turn.assistantText).length > 262_144 ||
                new TextEncoder().encode(turn.userText).length > 65_536
              )
                throw { code: 'invalid_state' }
              // Full persisted result is authoritative, even when streamed events were lost.
              current.text = turn.assistantText
              current.input = turn.userText
            }
            current.outcome = result.outcome
          }
          publish()
        }
        if (current.outcome) {
          try {
            await bridge.acknowledgeTurn(current.ticket)
          } catch (cause) {
            // A lost ack response is safe to retry; an absent ticket is already gone.
            if (errorCode(cause) !== 'not_found') throw cause
          }
          if (!active) return
          current.acknowledged = true
          publish()
          setRecovering(true)
          setDiscovery((n) => n + 1)
        } else if (active) timer = setTimeout(() => void poll(), 120)
      } catch (cause) {
        if (active) {
          current.error = errorCode(cause)
          publish()
        }
      }
    }
    void poll()
    return () => {
      active = false
      clearTimeout(timer)
    }
  }, [bridge, demo, ticketId, revision])

  async function start(
    sessionId: string,
    text: string,
    reviewed?: { draft: string; file: ReviewedProjectFile },
    requestProjectRead = false,
    requestChangeReview = false,
    requestPlan = false,
    memory?: string,
  ): Promise<boolean> {
    if (
      (requestChangeReview && (!requestProjectRead || !!reviewed)) ||
      (requestPlan && (!requestProjectRead || requestChangeReview || !!reviewed)) ||
      admission.current ||
      recovering ||
      (latest.current && !latest.current.acknowledged) ||
      !enabled ||
      !validInput(text)
    )
      return false
    const generation = lifetime.current
    const isCurrent = () => alive.current && generation === lifetime.current
    admission.current = true
    setStarting(true)
    setError(null)
    try {
      // Revalidate for every explicit send. Stale displayed policy cannot authorize it.
      // This pre-flight cannot create a ticket, so its failures stay plain errors and
      // never trigger pending-ticket discovery.
      if (!demo) {
        let status
        try {
          status = await bridge.providerStatus()
        } catch (cause) {
          if (isCurrent()) setError(errorCode(cause))
          return false
        }
        if (!isCurrent()) return false
        if (!allowsAttempt(status)) {
          if (isCurrent()) setError('provider_unavailable')
          return false
        }
      }
      async function requestTicket() {
        if (reviewed && bridge.environment === 'native') {
          try {
            return await bridge.startTurn(
              sessionId,
              reviewed.draft,
              reviewed.file,
              undefined,
              undefined,
              undefined,
              memory,
            )
          } catch (cause) {
            // A definite `file_changed` verdict arrives before any ticket exists, so
            // re-reading the file and resending once is safe (discover-never-resend
            // only governs uncertain outcomes). Refresh silently instead of nagging.
            if (errorCode(cause) !== 'file_changed') throw cause
            const fresh = await bridge.readText(reviewed.file.projectId, reviewed.file.path)
            return await bridge.startTurn(
              sessionId,
              reviewed.draft,
              {
                ...reviewed.file,
                content: fresh.content,
              },
              undefined,
              undefined,
              undefined,
              memory,
            )
          }
        }
        return requestProjectRead && bridge.environment === 'native'
          ? requestChangeReview
            ? await bridge.startTurn(sessionId, text, undefined, true, true, undefined, memory)
            : requestPlan
              ? await bridge.startTurn(sessionId, text, undefined, true, false, true, memory)
              : await bridge.startTurn(
                  sessionId,
                  text,
                  undefined,
                  true,
                  undefined,
                  undefined,
                  memory,
                )
          : await bridge.startTurn(
              sessionId,
              text,
              undefined,
              undefined,
              undefined,
              undefined,
              memory,
            )
      }
      const ticket = await requestTicket()
      if (!isCurrent()) {
        void bridge.stopTurn(ticket).catch(() => {})
        return false
      }
      if (ticket.sessionId !== sessionId || !ticket.turnId) throw { code: 'invalid_state' }
      const next = fresh(ticket, text)
      latest.current = next
      setJob(next)
      setStopRequested(false)
      setStopError(null)
      setStopping(false)
      return true
    } catch (cause) {
      if (isCurrent()) {
        setError(errorCode(cause))
        // A rejected/lost start reply may be uncertain. Discover, never resend.
        setRecovering(true)
        setDiscovery((n) => n + 1)
      }
      return false
    } finally {
      admission.current = false
      if (isCurrent()) setStarting(false)
    }
  }
  async function stop() {
    if (!job || job.outcome || stopping) return
    const generation = lifetime.current
    const current = () =>
      alive.current &&
      generation === lifetime.current &&
      !!latest.current &&
      same(latest.current.ticket, job.ticket)
    setStopping(true)
    setStopError(null)
    try {
      await bridge.stopTurn(job.ticket)
      if (current() && !latest.current?.outcome) setStopRequested(true)
    } catch (cause) {
      if (current()) setStopError(errorCode(cause))
    } finally {
      if (current()) setStopping(false)
    }
  }
  async function decideRead(approve: boolean) {
    const current = latest.current
    if (bridge.environment === 'native') {
      if (
        !current?.readApproval ||
        current.readApproval.requestId === decidedRead.current ||
        current.outcome ||
        decisionLock.current ||
        !bridge.decideProjectRead
      )
        return
      decisionLock.current = true
      setDeciding(true)
      const requestId = current.readApproval.requestId
      try {
        await bridge.decideProjectRead(current.ticket, requestId, approve)
        decidedRead.current = requestId
        if (alive.current && latest.current && same(latest.current.ticket, current.ticket)) {
          latest.current = { ...latest.current, readApproval: undefined }
          setJob(latest.current)
          setStopError(null)
        }
      } catch (cause) {
        if (alive.current && latest.current && same(latest.current.ticket, current.ticket))
          setStopError(errorCode(cause))
      } finally {
        decisionLock.current = false
        if (alive.current) setDeciding(false)
      }
      return
    }
    if (
      !demo ||
      !bridge.decideDemoRead ||
      !current?.demoReadPath ||
      current.outcome ||
      decisionLock.current
    )
      return
    decisionLock.current = true
    setDeciding(true)
    try {
      // Ticket validation and consuming the decision belong to the fixture bridge.
      await bridge.decideDemoRead(current.ticket, approve)
    } catch (cause) {
      if (alive.current && latest.current && same(latest.current.ticket, current.ticket))
        setStopError(errorCode(cause))
    } finally {
      decisionLock.current = false
      if (alive.current) setDeciding(false)
    }
  }
  async function runDemoReview(action: 'apply' | 'check') {
    const current = latest.current
    if (
      !demo ||
      !current?.demoDiff ||
      current.outcome?.status !== 'finished' ||
      current.outcome.turn.state !== 'completed' ||
      reviewLock.current
    )
      return
    const key = current.ticket
    const existing = review?.turnId === key.turnId ? review : null
    if (action === 'check' && existing?.apply !== 'applied') return
    if (action === 'apply' && existing?.apply) return
    reviewLock.current = true
    setReviewBusy(true)
    const isCurrent = () => alive.current && latest.current && same(latest.current.ticket, key)
    try {
      if (action === 'apply') {
        const apply = (await bridge.applyDemoDiff?.(key)) ?? 'unavailable'
        if (isCurrent()) setReview({ turnId: key.turnId, apply })
      } else {
        const check = (await bridge.checkDemoDiff?.(key)) ?? 'unavailable'
        if (isCurrent()) setReview({ turnId: key.turnId, apply: existing?.apply, check })
      }
    } catch {
      if (isCurrent())
        setReview(
          action === 'apply'
            ? { turnId: key.turnId, apply: 'unavailable' }
            : { turnId: key.turnId, apply: existing?.apply, check: 'unavailable' },
        )
    } finally {
      reviewLock.current = false
      if (alive.current) setReviewBusy(false)
    }
  }
  function retry() {
    if (job?.error === 'not_found' && !job.outcome) {
      setJob(null)
      setError(null)
      setRecovering(true)
      setDiscovery((n) => n + 1)
      return
    }
    setJob((current) => (current ? { ...current, error: null } : null))
    setRevision((n) => n + 1)
  }
  function rediscover() {
    setError(null)
    setRecovering(true)
    setDiscovery((n) => n + 1)
  }
  return {
    job,
    starting,
    recovering,
    error,
    stopError,
    stopRequested,
    stopping,
    deciding,
    decideRead,
    review: review?.turnId === job?.ticket.turnId ? review : null,
    reviewBusy,
    runDemoReview,
    start,
    stop,
    retry,
    rediscover,
    active: !!job && !job.outcome,
    locked: starting || recovering || (!!job && !job.acknowledged),
    completion: job?.outcome?.status === 'finished' ? job.outcome.turn : null,
  }
}
export type ChatTurnState = ReturnType<typeof useChatTurn>
