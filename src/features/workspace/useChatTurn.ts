import { useEffect, useRef, useState } from 'react'
import {
  allowsAttempt,
  errorCode,
  validInput,
  type Completion,
  type ErrorCode,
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
})

// One renderer admission at a time; backend still owns durable admission, deadlines,
// cancellation and completion. No renderer HTTP and no automatic prompt resend.
export function useChatTurn(bridge: WorkspaceBridge) {
  const [job, setJob] = useState<Job | null>(null)
  const [starting, setStarting] = useState(false)
  const [recovering, setRecovering] = useState(bridge.environment === 'native')
  const [error, setError] = useState<ErrorCode | null>(null)
  const [stopError, setStopError] = useState<ErrorCode | null>(null)
  const [stopRequested, setStopRequested] = useState(false)
  const [stopping, setStopping] = useState(false)
  const [revision, setRevision] = useState(0)
  const [discovery, setDiscovery] = useState(0)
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
    if (bridge.environment !== 'native') return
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
  }, [bridge, discovery])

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
  }, [bridge, ticketId, revision])

  async function start(sessionId: string, text: string): Promise<boolean> {
    if (
      admission.current ||
      recovering ||
      (latest.current && !latest.current.acknowledged) ||
      bridge.environment !== 'native' ||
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
      const status = await bridge.providerStatus()
      if (!isCurrent()) return false
      if (!allowsAttempt(status)) throw { code: 'provider_unavailable' }
      const ticket = await bridge.startTurn(sessionId, text)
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
