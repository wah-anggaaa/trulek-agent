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
  type Turn,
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
export type SessionTaskStatus = 'running' | 'done' | 'error'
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
const MAX_PARALLEL_TURNS = 4

// Concurrent turns run per session; the backend still owns durable admission,
// deadlines, cancellation and completion. No renderer HTTP and no automatic
// prompt resend. The returned view focuses one session while every live job
// keeps polling, so parallel sessions never share text, events or outcomes.
export function useChatTurn(bridge: WorkspaceBridge, focusSessionId?: string | null) {
  const demo = bridge.environment === 'fixture' && bridge.fileChatDemo === true
  const enabled = bridge.environment === 'native' || demo
  const [jobs, setJobs] = useState<Record<string, Job>>({})
  const [startFlags, setStartFlags] = useState<Record<string, { error: ErrorCode | null }>>({})
  const [startingIds, setStartingIds] = useState<ReadonlySet<string>>(new Set())
  const [completions, setCompletions] = useState<Turn[]>([])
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
  const admission = useRef(new Set<string>())
  const alive = useRef(false)
  const lifetime = useRef(0)
  const latest = useRef<Record<string, Job>>({})
  const completed = useRef(new Set<string>())
  const lastTouched = useRef<string | null>(null)
  useEffect(() => {
    latest.current = jobs
  }, [jobs])
  useEffect(() => {
    alive.current = true
    const generation = ++lifetime.current
    return () => {
      alive.current = false
      lifetime.current = generation + 1
      for (const current of Object.values(latest.current)) {
        if (!current.outcome) void bridge.stopTurn(current.ticket).catch(() => {})
      }
    }
  }, [bridge])

  // Recovery stays sequential: one bounded pending ticket per discovery cycle,
  // in backend order, never a new prompt.
  useEffect(() => {
    if (!enabled) return
    let active = true
    void bridge
      .pendingTurns()
      .then((tickets) => {
        if (!active) return
        if (tickets.length > MAX_PARALLEL_TURNS) throw { code: 'invalid_state' }
        const next = tickets[0]
        if (next && !latest.current[next.sessionId]) {
          lastTouched.current = next.sessionId
          latest.current = { ...latest.current, [next.sessionId]: fresh(next) }
          setJobs(latest.current)
          setStopRequested(false)
          setStopError(null)
          setStopping(false)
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

  const focusId =
    focusSessionId === undefined ? (lastTouched.current ?? null) : (focusSessionId ?? null)
  const job = focusId ? (jobs[focusId] ?? null) : null
  const starting = focusId ? startingIds.has(focusId) : false
  const focusStartError = focusId ? (startFlags[focusId]?.error ?? null) : null

  // One poller per live job; the schedule string only changes when jobs start
  // or settle, so streaming publishes never restart sibling pollers.
  const schedule = Object.entries(jobs)
    .filter(([, entry]) => !entry.acknowledged)
    .map(([id]) => id)
    .sort()
    .join(',')
  useEffect(() => {
    if (!enabled || !schedule) return
    let active = true
    const timers = new Map<string, ReturnType<typeof setTimeout>>()
    for (const sessionId of schedule.split(',').filter(Boolean)) {
      const published = latest.current[sessionId]
      if (!published || published.acknowledged) continue
      const current: Job = { ...published, error: null }
      const publish = () => {
        if (active) {
          latest.current = { ...latest.current, [sessionId]: { ...current } }
          setJobs(latest.current)
        }
      }
      const surfaceCompletion = () => {
        const outcome = current.outcome
        if (outcome?.status === 'finished' && !completed.current.has(current.ticket.turnId)) {
          completed.current.add(current.ticket.turnId)
          const turn = outcome.turn
          setCompletions((prev) => [...prev, turn])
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
              current.readApproval =
                request?.requestId === decidedRead.current ? undefined : request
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
            surfaceCompletion()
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
          } else if (active)
            timers.set(
              sessionId,
              setTimeout(() => void poll(), 120),
            )
        } catch (cause) {
          if (active) {
            current.error = errorCode(cause)
            publish()
          }
        }
      }
      void poll()
    }
    return () => {
      active = false
      for (const timer of timers.values()) clearTimeout(timer)
    }
  }, [bridge, demo, enabled, schedule, revision])

  async function start(
    sessionId: string,
    text: string,
    reviewed?: { draft: string; file: ReviewedProjectFile },
    requestProjectRead = false,
    requestChangeReview = false,
    requestPlan = false,
    memory?: string,
  ): Promise<boolean> {
    const liveCount = Object.values(latest.current).filter((entry) => !entry.acknowledged).length
    const existing = latest.current[sessionId]
    const alreadyLive = existing && !existing.acknowledged
    if (
      (requestChangeReview && (!requestProjectRead || !!reviewed)) ||
      (requestPlan && (!requestProjectRead || requestChangeReview || !!reviewed)) ||
      admission.current.has(sessionId) ||
      recovering ||
      alreadyLive ||
      liveCount >= MAX_PARALLEL_TURNS ||
      !enabled ||
      !validInput(text)
    )
      return false
    const generation = lifetime.current
    const isCurrent = () => alive.current && generation === lifetime.current
    admission.current.add(sessionId)
    lastTouched.current = sessionId
    setStartingIds((prev) => new Set(prev).add(sessionId))
    setStartFlags((prev) => ({ ...prev, [sessionId]: { error: null } }))
    try {
      // Revalidate for every explicit send. Stale displayed policy cannot authorize it.
      // This pre-flight cannot create a ticket, so its failures stay plain errors and
      // never trigger pending-ticket discovery.
      if (!demo) {
        let status
        try {
          status = await bridge.providerStatus()
        } catch (cause) {
          if (isCurrent()) {
            setStartFlags((prev) => ({ ...prev, [sessionId]: { error: errorCode(cause) } }))
          }
          return false
        }
        if (!isCurrent()) return false
        if (!allowsAttempt(status)) {
          if (isCurrent()) {
            setStartFlags((prev) => ({ ...prev, [sessionId]: { error: 'provider_unavailable' } }))
          }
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
            const freshFile = await bridge.readText(reviewed.file.projectId, reviewed.file.path)
            return await bridge.startTurn(
              sessionId,
              reviewed.draft,
              {
                ...reviewed.file,
                content: freshFile.content,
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
      latest.current = { ...latest.current, [sessionId]: next }
      setJobs(latest.current)
      setStopRequested(false)
      setStopError(null)
      setStopping(false)
      return true
    } catch (cause) {
      if (isCurrent()) {
        setStartFlags((prev) => ({ ...prev, [sessionId]: { error: errorCode(cause) } }))
        // A rejected/lost start reply may be uncertain. Discover, never resend.
        setRecovering(true)
        setDiscovery((n) => n + 1)
      }
      return false
    } finally {
      admission.current.delete(sessionId)
      setStartingIds((prev) => {
        const next = new Set(prev)
        next.delete(sessionId)
        return next
      })
    }
  }
  async function stop() {
    const current = job
    if (!current || current.outcome || stopping || !focusId) return
    const sessionId = focusId
    const generation = lifetime.current
    const stillCurrent = () =>
      alive.current &&
      generation === lifetime.current &&
      !!latest.current[sessionId] &&
      same(latest.current[sessionId].ticket, current.ticket)
    setStopping(true)
    setStopError(null)
    try {
      await bridge.stopTurn(current.ticket)
      if (stillCurrent() && !latest.current[sessionId]?.outcome) setStopRequested(true)
    } catch (cause) {
      if (stillCurrent()) setStopError(errorCode(cause))
    } finally {
      if (stillCurrent()) setStopping(false)
    }
  }
  async function decideRead(approve: boolean) {
    const sessionId = focusId
    const current = sessionId ? (latest.current[sessionId] ?? null) : null
    if (bridge.environment === 'native') {
      if (
        !current?.readApproval ||
        current.readApproval.requestId === decidedRead.current ||
        current.outcome ||
        decisionLock.current ||
        !bridge.decideProjectRead ||
        !sessionId
      )
        return
      decisionLock.current = true
      setDeciding(true)
      const requestId = current.readApproval.requestId
      try {
        await bridge.decideProjectRead(current.ticket, requestId, approve)
        decidedRead.current = requestId
        const live = latest.current[sessionId]
        if (alive.current && live && same(live.ticket, current.ticket)) {
          latest.current = { ...latest.current, [sessionId]: { ...live, readApproval: undefined } }
          setJobs(latest.current)
          setStopError(null)
        }
      } catch (cause) {
        const live = latest.current[sessionId]
        if (alive.current && live && same(live.ticket, current.ticket))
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
      const live = sessionId ? (latest.current[sessionId] ?? null) : null
      if (alive.current && live && same(live.ticket, current.ticket)) setStopError(errorCode(cause))
    } finally {
      decisionLock.current = false
      if (alive.current) setDeciding(false)
    }
  }
  async function runDemoReview(action: 'apply' | 'check') {
    const current = job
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
    const isCurrent = () => {
      const live = focusId ? (latest.current[focusId] ?? null) : null
      return alive.current && !!live && same(live.ticket, key)
    }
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
  function retry(sessionId?: string) {
    const targetId = sessionId ?? focusId
    const current = targetId ? (latest.current[targetId] ?? null) : null
    if (current?.error === 'not_found' && !current.outcome && targetId) {
      const rest = { ...latest.current }
      delete rest[targetId]
      latest.current = rest
      setJobs(rest)
      setError(null)
      setRecovering(true)
      setDiscovery((n) => n + 1)
      return
    }
    if (targetId && current) {
      latest.current = {
        ...latest.current,
        [targetId]: { ...current, error: null },
      }
      setJobs(latest.current)
    }
    setRevision((n) => n + 1)
  }
  function rediscover() {
    setError(null)
    setRecovering(true)
    setDiscovery((n) => n + 1)
  }
  function drainCompletions() {
    setCompletions([])
  }
  function statusFor(sessionId: string): SessionTaskStatus | null {
    const entry = jobs[sessionId]
    if (!entry) return startingIds.has(sessionId) ? 'running' : null
    if (entry.error) return 'error'
    if (!entry.outcome) return 'running'
    return entry.outcome.status === 'finished' ? 'done' : 'error'
  }
  return {
    job,
    jobs,
    focusSessionId: focusId,
    starting,
    recovering,
    error: focusStartError ?? error,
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
    statusFor,
    completions,
    drainCompletions,
    active: !!job && !job.outcome,
    locked: starting || recovering || (!!job && !job.acknowledged),
    completion: job?.outcome?.status === 'finished' ? job.outcome.turn : null,
  }
}
export type ChatTurnState = ReturnType<typeof useChatTurn>
