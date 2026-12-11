import { useCallback, useEffect, useRef, useState } from 'react'
import {
  errorCode,
  validSessionTitle,
  type ErrorCode,
  type Locale,
  type Session,
  type Turn,
  type WorkspaceBridge,
} from '../../lib/contracts'

const MAX_HISTORY_BYTES = 2 * 1024 * 1024
function boundedHistory(rows: Turn[]) {
  const accepted: Turn[] = []
  let bytes = 0
  for (const row of [...rows].reverse()) {
    const size =
      new TextEncoder().encode(row.userText).length +
      new TextEncoder().encode(row.assistantText).length
    if (accepted.length === 200 || bytes + size > MAX_HISTORY_BYTES)
      return { turns: accepted.reverse(), historyLimited: true }
    accepted.push(row)
    bytes += size
  }
  return { turns: accepted.reverse(), historyLimited: false }
}

export function useSessions(bridge: WorkspaceBridge, projectId: string | null, locale: Locale) {
  const scope = projectId ?? ''
  const currentScope = useRef(scope)
  const listRequest = useRef(0)
  const historyRequest = useRef(0)
  // Completed live turns may be ahead of a fetched page; never page from UI rows.
  const historyCursor = useRef(0)
  const creating = useRef(false)
  const sessionOffset = useRef(0)
  const [createBusy, setCreateBusy] = useState(false)
  const [data, setData] = useState<{
    scope: string
    rows: Session[]
    selected: Session | null
    turns: Turn[]
    hasMore: boolean
    hasMoreTurns: boolean
    historyLimited: boolean
  }>({
    scope,
    rows: [],
    selected: null,
    turns: [],
    hasMore: false,
    hasMoreTurns: false,
    historyLimited: false,
  })
  const [listBusy, setListBusy] = useState(true)
  const [historyBusy, setHistoryBusy] = useState(false)
  const [error, setError] = useState<ErrorCode | null>(null)
  const [historyError, setHistoryError] = useState<ErrorCode | null>(null)
  useEffect(() => {
    let alive = true
    const token = ++listRequest.current
    const listCounter = listRequest
    const historyCounter = historyRequest
    currentScope.current = scope
    sessionOffset.current = 0
    historyCounter.current++
    if (bridge.environment === 'unavailable') return

    void bridge
      .listSessions(projectId, 0)
      .then((rows) => {
        if (alive && token === listRequest.current) {
          sessionOffset.current = rows.length
          setError(null)
          setHistoryError(null)
          setHistoryBusy(false)
          setData({
            scope,
            rows,
            selected: null,
            turns: [],
            hasMore: rows.length === 50,
            hasMoreTurns: false,
            historyLimited: false,
          })
        }
      })
      .catch((cause: unknown) => {
        if (alive && token === listRequest.current) {
          setData({
            scope,
            rows: [],
            selected: null,
            turns: [],
            hasMore: false,
            hasMoreTurns: false,
            historyLimited: false,
          })
          setError(errorCode(cause))
        }
      })
      .finally(() => {
        if (alive && token === listRequest.current) setListBusy(false)
      })
    return () => {
      alive = false
      listCounter.current++
      historyCounter.current++
    }
  }, [bridge, projectId, scope])
  const view =
    data.scope === scope
      ? data
      : {
          scope,
          rows: [],
          selected: null,
          turns: [],
          hasMore: false,
          hasMoreTurns: false,
          historyLimited: false,
        }

  async function refresh(more = false) {
    if (listBusy || creating.current || bridge.environment === 'unavailable') return
    const token = ++listRequest.current
    setListBusy(true)
    setError(null)
    try {
      const offset = more ? sessionOffset.current : 0
      const rows = await bridge.listSessions(projectId, offset)
      if (currentScope.current !== scope || token !== listRequest.current) return
      sessionOffset.current = offset + rows.length
      setData((old) => ({
        ...old,
        rows: more
          ? [
              ...old.rows,
              ...rows.filter((s) => !old.rows.some((existing) => existing.id === s.id)),
            ].slice(-250)
          : rows,
        hasMore: rows.length === 50,
      }))
    } catch (cause) {
      if (currentScope.current === scope && token === listRequest.current)
        setError(errorCode(cause))
    } finally {
      if (currentScope.current === scope && token === listRequest.current) setListBusy(false)
    }
  }
  async function create(title: string): Promise<boolean> {
    if (
      creating.current ||
      listBusy ||
      !validSessionTitle(title) ||
      bridge.environment === 'unavailable'
    )
      return false
    creating.current = true
    setCreateBusy(true)
    const token = ++listRequest.current
    setListBusy(true)
    setError(null)
    try {
      const next = await bridge.createSession({
        projectId,
        title: title.trim(),
        locale,
        accessMode: 'read_only',
      })
      if (currentScope.current !== scope || token !== listRequest.current) return false
      // Inserting at the head shifts backend offsets. If the window is full,
      // its displaced tail must be fetched again rather than skipped.
      sessionOffset.current += view.rows.length >= 250 ? 0 : 1
      historyRequest.current++
      setHistoryBusy(false)
      setHistoryError(null)
      setData((old) => ({
        ...old,
        rows: [next, ...old.rows].slice(0, 250),
        hasMore: old.hasMore || old.rows.length >= 250,
        selected: next,
        turns: [],
        hasMoreTurns: false,
        historyLimited: false,
      }))
      return true
    } catch (cause) {
      if (currentScope.current === scope && token === listRequest.current)
        setError(errorCode(cause))
      return false
    } finally {
      creating.current = false
      setCreateBusy(false)
      if (currentScope.current === scope && token === listRequest.current) setListBusy(false)
    }
  }
  async function select(next: Session, more = false) {
    const token = ++historyRequest.current
    setHistoryBusy(true)
    setHistoryError(null)
    setData((old) => ({
      ...old,
      selected: next,
      turns: more ? old.turns : [],
      hasMoreTurns: false,
      historyLimited: more && old.historyLimited,
    }))
    try {
      const after = more ? historyCursor.current : 0
      const rows = await bridge.listTurns(next.id, after)
      if (currentScope.current !== scope || token !== historyRequest.current) return
      historyCursor.current = rows.at(-1)?.ordinal ?? after
      setData((old) => {
        const history = boundedHistory(
          [
            ...old.turns,
            ...rows.filter((t) => !old.turns.some((existing) => existing.id === t.id)),
          ].sort((a, b) => a.ordinal - b.ordinal),
        )
        return {
          ...old,
          ...history,
          historyLimited: old.historyLimited || history.historyLimited,
          hasMoreTurns: rows.length > 0,
        }
      })
    } catch (cause) {
      if (currentScope.current === scope && token === historyRequest.current)
        setHistoryError(errorCode(cause))
    } finally {
      if (currentScope.current === scope && token === historyRequest.current) setHistoryBusy(false)
    }
  }
  function close() {
    historyRequest.current++
    setData((old) => ({
      ...old,
      selected: null,
      turns: [],
      hasMoreTurns: false,
      historyLimited: false,
    }))
    setHistoryError(null)
    setHistoryBusy(false)
  }
  const acceptTurn = useCallback((turn: Turn) => {
    setData((old) => {
      if (old.selected?.id !== turn.sessionId) return old
      const exists = old.turns.some((row) => row.id === turn.id)
      const history = boundedHistory(
        (exists
          ? old.turns.map((row) => (row.id === turn.id ? turn : row))
          : [...old.turns, turn]
        ).sort((a, b) => a.ordinal - b.ordinal),
      )
      return {
        ...old,
        ...history,
        historyLimited: old.historyLimited || history.historyLimited,
      }
    })
  }, [])
  return {
    acceptTurn,
    ...view,
    listBusy:
      bridge.environment !== 'unavailable' && (data.scope !== scope || listBusy || createBusy),
    historyBusy: data.scope === scope && historyBusy,
    error: data.scope === scope ? error : null,
    historyError: data.scope === scope ? historyError : null,
    refresh,
    create,
    select,
    close,
  }
}
export type SessionsState = ReturnType<typeof useSessions>
