import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import type { Session, Turn } from '../../lib/contracts'
import { useSessions } from './useSessions'
function deferred<T>() {
  let resolve!: (value: T) => void
  const promise = new Promise<T>((done) => {
    resolve = done
  })
  return { promise, resolve }
}
const session = (id: string, projectId: string | null = null): Session => ({
  id,
  projectId,
  title: id,
  locale: 'id',
  backend: 'text',
  accessMode: 'read_only',
})
const turn = (ordinal: number): Turn => ({
  id: `t${ordinal}`,
  sessionId: 'a',
  ordinal,
  state: 'completed',
  userText: 'Synthetic unit-test input',
  assistantText: 'Synthetic unit-test stored output',
  errorCode: null,
})
describe('session scope and request lifecycle', () => {
  it('ignores an old scope response after switching projects', async () => {
    const old = deferred<Session[]>()
    const api = {
      ...createPreviewBridge(),
      listSessions: vi
        .fn()
        .mockReturnValueOnce(old.promise)
        .mockResolvedValue([session('project-session', 'p1')]),
    }
    const { result, rerender } = renderHook(({ projectId }) => useSessions(api, projectId, 'id'), {
      initialProps: { projectId: null as string | null },
    })
    rerender({ projectId: 'p1' })
    await waitFor(() => expect(result.current.rows[0]?.id).toBe('project-session'))
    await act(async () => old.resolve([session('old-scope')]))
    expect(result.current.rows.map((s) => s.id)).toEqual(['project-session'])
    expect(result.current.selected).toBeNull()
    expect(api.listSessions.mock.calls).toEqual([
      [null, 0],
      ['p1', 0],
    ])
  })
  it('last history selection wins and closing invalidates pending history', async () => {
    const first = deferred<Turn[]>()
    const second = deferred<Turn[]>()
    const api = {
      ...createPreviewBridge(),
      listSessions: vi.fn().mockResolvedValue([session('a'), session('b')]),
      listTurns: vi.fn().mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise),
    }
    const { result } = renderHook(() => useSessions(api, null, 'id'))
    await waitFor(() => expect(result.current.listBusy).toBe(false))
    let a!: Promise<void>
    let b!: Promise<void>
    act(() => {
      a = result.current.select(session('a'))
    })
    act(() => {
      b = result.current.select(session('b'))
    })
    await act(async () => {
      first.resolve([turn(1)])
      await a
    })
    expect(result.current.selected?.id).toBe('b')
    expect(result.current.turns).toEqual([])
    act(() => result.current.close())
    await act(async () => {
      second.resolve([turn(2)])
      await b
    })
    expect(result.current.selected).toBeNull()
    expect(result.current.turns).toEqual([])
  })
  it('admits only one create, never optimistically invents a persisted session', async () => {
    const pending = deferred<Session>()
    const api = {
      ...createPreviewBridge(),
      listSessions: vi.fn().mockResolvedValue([]),
      createSession: vi.fn().mockReturnValue(pending.promise),
    }
    const { result } = renderHook(() => useSessions(api, null, 'en'))
    await waitFor(() => expect(result.current.listBusy).toBe(false))
    let creation!: Promise<boolean>
    act(() => {
      creation = result.current.create('Created')
    })
    expect(result.current.rows).toEqual([])
    await act(async () => {
      expect(await result.current.create('Duplicate')).toBe(false)
    })
    expect(api.createSession).toHaveBeenCalledTimes(1)
    await act(async () => {
      pending.resolve(session('created'))
      await creation
    })
    expect(result.current.selected?.id).toBe('created')
  })
  it('uses session offsets and caps accumulated history even with short byte-bounded pages', async () => {
    let ordinal = 0
    const api = {
      ...createPreviewBridge(),
      listSessions: vi
        .fn()
        .mockResolvedValue(Array.from({ length: 50 }, (_, i) => session(`s${i}`))),
      listTurns: vi
        .fn()
        .mockImplementation(async () => Array.from({ length: 19 }, () => turn(++ordinal))),
    }
    const { result } = renderHook(() => useSessions(api, null, 'id'))
    await waitFor(() => expect(result.current.rows).toHaveLength(50))
    await act(async () => result.current.refresh(true))
    expect(api.listSessions).toHaveBeenLastCalledWith(null, 50)
    expect(result.current.rows).toHaveLength(50) // Duplicate IDs never become duplicate rows.
    await act(async () => result.current.refresh(true))
    expect(api.listSessions).toHaveBeenLastCalledWith(null, 100) // Offset advances even when rows deduplicate.
    for (let i = 0; i < 12; i++) await act(async () => result.current.select(session('a'), i > 0))
    expect(api.listTurns.mock.calls[1]).toEqual(['a', 19])
    expect(result.current.turns).toHaveLength(200)
  })
  it('maps list/history failures to safe codes and keeps existing rows on refresh failure', async () => {
    const api = {
      ...createPreviewBridge(),
      listSessions: vi
        .fn()
        .mockResolvedValueOnce([session('a')])
        .mockRejectedValue({ code: 'backend_failed', message: 'private' }),
      listTurns: vi.fn().mockRejectedValue({ code: 'unknown', message: 'private' }),
    }
    const { result } = renderHook(() => useSessions(api, null, 'id'))
    await waitFor(() => expect(result.current.rows).toHaveLength(1))
    await act(async () => result.current.refresh())
    expect(result.current.rows).toHaveLength(1)
    expect(result.current.error).toBe('backend_failed')
    await act(async () => result.current.select(session('a')))
    expect(result.current.historyError).toBe('io')
    expect(result.current.turns).toEqual([])
  })
  it('bounds rendered history bytes independently of the turn-count cap', async () => {
    let ordinal = 0
    const api = {
      ...createPreviewBridge(),
      listSessions: vi.fn().mockResolvedValue([]),
      listTurns: vi.fn().mockImplementation(async () =>
        Array.from({ length: 4 }, () => ({
          ...turn(++ordinal),
          assistantText: 'x'.repeat(250 * 1024),
        })),
      ),
    }
    const { result } = renderHook(() => useSessions(api, null, 'id'))
    await waitFor(() => expect(result.current.listBusy).toBe(false))
    for (let i = 0; i < 3; i++) await act(async () => result.current.select(session('a'), i > 0))
    expect(result.current.historyLimited).toBe(true)
    expect(result.current.turns).toHaveLength(8)
    expect(result.current.turns.at(-1)?.ordinal).toBe(12)
    act(() => result.current.acceptTurn({ ...turn(13), assistantText: 'x'.repeat(250 * 1024) }))
    expect(result.current.turns.at(-1)?.ordinal).toBe(13)
  })
  it('keeps a live completion while paging from the backend cursor, not its later ordinal', async () => {
    const api = {
      ...createPreviewBridge(),
      listSessions: vi.fn().mockResolvedValue([session('a')]),
      listTurns: vi
        .fn()
        .mockResolvedValueOnce([turn(1)])
        .mockResolvedValueOnce([turn(2)])
        .mockResolvedValueOnce([turn(3)])
        .mockResolvedValue([]),
    }
    const { result } = renderHook(() => useSessions(api, null, 'id'))
    await waitFor(() => expect(result.current.listBusy).toBe(false))
    await act(async () => result.current.select(session('a')))
    act(() => result.current.acceptTurn(turn(3)))
    expect(result.current.turns.map((t) => t.ordinal)).toEqual([1, 3])
    await act(async () => result.current.select(session('a'), true))
    expect(api.listTurns).toHaveBeenLastCalledWith('a', 1)
    expect(result.current.turns.map((t) => t.ordinal)).toEqual([1, 2, 3])
    await act(async () => result.current.select(session('a'), true))
    expect(api.listTurns).toHaveBeenLastCalledWith('a', 2)
    await act(async () => result.current.select(session('a'), true))
    expect(api.listTurns).toHaveBeenLastCalledWith('a', 3)
    expect(result.current.hasMoreTurns).toBe(false)
    expect(result.current.turns).toHaveLength(3)
  })
  it('does not replace a durable live completion with an older in-flight history snapshot', async () => {
    const pending = deferred<Turn[]>()
    const api = {
      ...createPreviewBridge(),
      listSessions: vi.fn().mockResolvedValue([session('a')]),
      listTurns: vi.fn().mockReturnValue(pending.promise),
    }
    const { result } = renderHook(() => useSessions(api, null, 'id'))
    await waitFor(() => expect(result.current.listBusy).toBe(false))
    let loading!: Promise<void>
    act(() => {
      loading = result.current.select(session('a'))
    })
    act(() => result.current.acceptTurn(turn(1)))
    await act(async () => {
      pending.resolve([{ ...turn(1), state: 'running', assistantText: 'older partial' }])
      await loading
    })
    expect(result.current.turns).toEqual([turn(1)])
    act(() => result.current.acceptTurn({ ...turn(2), sessionId: 'other' }))
    expect(result.current.turns).toEqual([turn(1)])
  })
  it('keeps new live turns in a bounded history window and permits continued paging', async () => {
    const api = {
      ...createPreviewBridge(),
      listSessions: vi.fn().mockResolvedValue([session('a')]),
      listTurns: vi
        .fn()
        .mockImplementation(async (_id: string, after: number) =>
          Array.from({ length: 20 }, (_, i) => turn(after + i + 1)),
        ),
    }
    const { result } = renderHook(() => useSessions(api, null, 'en'))
    await waitFor(() => expect(result.current.listBusy).toBe(false))
    for (let i = 0; i < 11; i++) await act(async () => result.current.select(session('a'), i > 0))
    expect(result.current.turns[0].ordinal).toBe(21)
    expect(result.current.turns.at(-1)?.ordinal).toBe(220)
    expect(result.current.hasMoreTurns).toBe(true)
    act(() => result.current.acceptTurn(turn(221)))
    expect(result.current.turns).toHaveLength(200)
    expect(result.current.turns.at(-1)?.ordinal).toBe(221)
    await act(async () => result.current.select(session('a')))
    expect(result.current.turns[0].ordinal).toBe(1)
  })
  it('shows later session pages beyond 250 and refresh returns to the beginning', async () => {
    const all = Array.from({ length: 301 }, (_, i) => session(`s${i}`))
    const api = {
      ...createPreviewBridge(),
      listSessions: vi
        .fn()
        .mockImplementation(async (_id: string | null, offset: number) =>
          all.slice(offset, offset + 50),
        ),
    }
    const { result } = renderHook(() => useSessions(api, null, 'en'))
    await waitFor(() => expect(result.current.rows).toHaveLength(50))
    for (let i = 0; i < 6; i++) await act(async () => result.current.refresh(true))
    expect(result.current.rows).toHaveLength(250)
    expect(result.current.rows.at(-1)?.id).toBe('s300')
    expect(result.current.hasMore).toBe(false)
    await act(async () => result.current.refresh())
    expect(result.current.rows[0].id).toBe('s0')
  })
  it('does not skip the displaced tail when creating a session in a full window', async () => {
    const all = Array.from({ length: 301 }, (_, i) => session(`s${i}`))
    const api = {
      ...createPreviewBridge(),
      listSessions: vi
        .fn()
        .mockImplementation(async (_id: string | null, offset: number) =>
          all.slice(offset, offset + 50),
        ),
      createSession: vi.fn().mockImplementation(async () => {
        const created = session('new')
        all.unshift(created)
        return created
      }),
    }
    const { result } = renderHook(() => useSessions(api, null, 'en'))
    await waitFor(() => expect(result.current.rows).toHaveLength(50))
    for (let i = 0; i < 6; i++) await act(async () => result.current.refresh(true))
    expect(result.current.hasMore).toBe(false)
    expect(result.current.rows.at(-1)?.id).toBe('s300')
    await act(async () => {
      expect(await result.current.create('new')).toBe(true)
    })
    expect(result.current.selected?.id).toBe('new')
    expect(result.current.rows.at(-1)?.id).toBe('s299')
    expect(result.current.hasMore).toBe(true)
    await act(async () => result.current.refresh(true))
    expect(api.listSessions).toHaveBeenLastCalledWith(null, 301)
    expect(result.current.rows.at(-1)?.id).toBe('s300')
    expect(result.current.rows).toHaveLength(250)
    expect(result.current.hasMore).toBe(false)
  })
  it('keeps the truncated-history warning through an empty final page until explicit refresh', async () => {
    const api = {
      ...createPreviewBridge(),
      listSessions: vi.fn().mockResolvedValue([session('a')]),
      listTurns: vi
        .fn()
        .mockResolvedValueOnce([turn(1)])
        .mockResolvedValue([]),
    }
    const { result } = renderHook(() => useSessions(api, null, 'en'))
    await waitFor(() => expect(result.current.listBusy).toBe(false))
    await act(async () => result.current.select(session('a')))
    act(() => {
      for (let i = 2; i <= 201; i++) result.current.acceptTurn(turn(i))
    })
    expect(result.current.historyLimited).toBe(true)
    await act(async () => result.current.select(session('a'), true))
    expect(result.current.historyLimited).toBe(true)
    expect(result.current.hasMoreTurns).toBe(false)
    expect(result.current.turns.at(-1)?.ordinal).toBe(201)
    await act(async () => result.current.select(session('a')))
    expect(result.current.historyLimited).toBe(false)
  })
})
