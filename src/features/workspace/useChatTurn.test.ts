import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import {
  allowsAttempt,
  validInput,
  type ProviderStatus,
  type Turn,
  type TurnPoll,
  type TurnTicket,
  type WorkspaceBridge,
} from '../../lib/contracts'
import { useChatTurn } from './useChatTurn'
const ticket = { sessionId: 's1', turnId: 't1' }
const status: ProviderStatus = {
  config: { preset: 'open_ai', model: 'test-model' },
  liveEnabled: true,
  blocked: false,
  closed: false,
  pendingTickets: 0,
  recoveredTurns: 0,
}
const turn: Turn = {
  id: 't1',
  sessionId: 's1',
  ordinal: 1,
  userText: 'unit test input',
  assistantText: 'authoritative persisted output',
  state: 'completed',
  errorCode: null,
}
function deferred<T>() {
  let resolve!: (value: T) => void
  const promise = new Promise<T>((done) => {
    resolve = done
  })
  return { resolve, promise }
}
function api(): WorkspaceBridge {
  return {
    ...createPreviewBridge(),
    environment: 'native',
    providerStatus: vi.fn().mockResolvedValue(status),
    pendingTurns: vi.fn().mockResolvedValue([]),
    startTurn: vi.fn().mockResolvedValue(ticket),
    pollTurn: vi.fn(() => new Promise<TurnPoll>(() => {})),
    stopTurn: vi.fn().mockResolvedValue(true),
    acknowledgeTurn: vi.fn().mockResolvedValue(undefined),
  }
}
async function ready(bridge: WorkspaceBridge) {
  const hook = renderHook(() => useChatTurn(bridge))
  await waitFor(() => expect(hook.result.current.recovering).toBe(false))
  return hook
}

describe('renderer turn lifecycle (injected IPC only, never real inference)', () => {
  it('rejects preview, invalid byte-sized input and disabled/blocked/closed policy', async () => {
    const preview = createPreviewBridge()
    const noStart = vi.spyOn(preview, 'startTurn')
    const hook = renderHook(() => useChatTurn(preview))
    await act(async () => {
      expect(await hook.result.current.start('s1', 'hello')).toBe(false)
    })
    expect(noStart).not.toHaveBeenCalled()
    expect(validInput('🙂'.repeat(16_384))).toBe(true)
    expect(validInput('🙂'.repeat(16_385))).toBe(false)
    expect(validInput('hello\0')).toBe(false)
    for (const s of [
      { ...status, liveEnabled: false },
      { ...status, blocked: true },
      { ...status, closed: true },
      { ...status, config: null },
      { ...status, pendingTickets: 4 },
    ])
      expect(allowsAttempt(s)).toBe(false)
    const bridge = api()
    vi.mocked(bridge.providerStatus).mockResolvedValue({ ...status, blocked: true })
    const native = await ready(bridge)
    await act(async () => {
      expect(await native.result.current.start('s1', 'hello')).toBe(false)
    })
    expect(bridge.startTurn).not.toHaveBeenCalled()
    expect(native.result.current.error).toBe('provider_unavailable')
  })
  it('admits one start, reconciles ordered text with the durable result, and acknowledges only the result', async () => {
    const bridge = api(),
      first = deferred<TurnPoll>(),
      last = deferred<TurnPoll>()
    vi.mocked(bridge.pollTurn).mockReturnValueOnce(first.promise).mockReturnValueOnce(last.promise)
    const hook = await ready(bridge)
    await act(async () => {
      const one = hook.result.current.start('s1', 'unit test input')
      expect(await hook.result.current.start('s1', 'duplicate')).toBe(false)
      expect(await one).toBe(true)
    })
    expect(bridge.startTurn).toHaveBeenCalledTimes(1)
    await act(async () =>
      first.resolve({
        events: [
          { ...ticket, sequence: 1, kind: { type: 'text_delta', text: 'partial' } },
          { ...ticket, sequence: 1, kind: { type: 'text_delta', text: 'duplicate' } },
          {
            sessionId: 'other',
            turnId: 'other',
            sequence: 99,
            kind: { type: 'text_delta', text: 'foreign' },
          },
          { ...ticket, sequence: 3, kind: { type: 'turn_completed' } },
        ],
        outcome: null,
      }),
    )
    expect(hook.result.current.job?.text).toBe('partial')
    expect(bridge.acknowledgeTurn).not.toHaveBeenCalled()
    await waitFor(() => expect(bridge.pollTurn).toHaveBeenCalledTimes(2))
    await act(async () => last.resolve({ events: [], outcome: { status: 'finished', turn } }))
    await waitFor(() => expect(hook.result.current.job?.acknowledged).toBe(true))
    expect(hook.result.current.job?.text).toBe(turn.assistantText)
    expect(bridge.acknowledgeTurn).toHaveBeenCalledWith(ticket)
  })
  it('Stop requests cancellation but retains the active ticket until backend completion', async () => {
    const bridge = api(),
      pending = deferred<TurnPoll>()
    vi.mocked(bridge.pollTurn).mockReturnValue(pending.promise)
    const hook = await ready(bridge)
    await act(async () => {
      await hook.result.current.start('s1', 'hello')
    })
    await act(async () => {
      await hook.result.current.stop()
    })
    expect(hook.result.current.stopRequested).toBe(true)
    expect(hook.result.current.active).toBe(true)
    expect(hook.result.current.locked).toBe(true)
    expect(bridge.acknowledgeTurn).not.toHaveBeenCalled()
    await act(async () =>
      pending.resolve({
        events: [],
        outcome: {
          status: 'finished',
          turn: {
            ...turn,
            state: 'cancelled',
            errorCode: 'cancelled',
            assistantText: 'persisted partial',
          },
        },
      }),
    )
    await waitFor(() => expect(hook.result.current.active).toBe(false))
    expect(hook.result.current.job?.text).toBe('persisted partial')
  })
  it('pauses on poll failure and retries acknowledgment without resending or repolling a completed outcome', async () => {
    const bridge = api()
    vi.mocked(bridge.pollTurn)
      .mockRejectedValueOnce({ code: 'busy', raw: 'never display this' })
      .mockResolvedValueOnce({ events: [], outcome: { status: 'finished', turn } })
    vi.mocked(bridge.acknowledgeTurn)
      .mockRejectedValueOnce({ code: 'io' })
      .mockRejectedValueOnce({ code: 'not_found' })
    const hook = await ready(bridge)
    await act(async () => {
      await hook.result.current.start('s1', 'hello')
    })
    await waitFor(() => expect(hook.result.current.job?.error).toBe('busy'))
    act(() => hook.result.current.retry())
    await waitFor(() => expect(hook.result.current.job?.error).toBe('io'))
    expect(hook.result.current.job?.outcome?.status).toBe('finished')
    act(() => hook.result.current.retry())
    await waitFor(() => expect(hook.result.current.job?.acknowledged).toBe(true))
    expect(bridge.pollTurn).toHaveBeenCalledTimes(2)
    expect(bridge.startTurn).toHaveBeenCalledTimes(1)
    expect(hook.result.current.job?.error).toBeNull()
  })
  it('recovers all bounded pending tickets sequentially after remount, never starting a new prompt', async () => {
    const bridge = api(),
      second: TurnTicket = { sessionId: 's2', turnId: 't2' }
    vi.mocked(bridge.pendingTurns)
      .mockResolvedValueOnce([ticket, second])
      .mockResolvedValueOnce([second])
      .mockResolvedValue([])
    vi.mocked(bridge.pollTurn).mockImplementation(async (t) => ({
      events: [],
      outcome: { status: 'finished', turn: { ...turn, id: t.turnId, sessionId: t.sessionId } },
    }))
    const hook = renderHook(() => useChatTurn(bridge))
    await waitFor(() => expect(bridge.acknowledgeTurn).toHaveBeenCalledTimes(2))
    await waitFor(() => expect(hook.result.current.locked).toBe(false))
    expect(bridge.startTurn).not.toHaveBeenCalled()
    expect(vi.mocked(bridge.pollTurn).mock.calls.map((call) => call[0])).toEqual([ticket, second])
  })
  it('blocks admission when recovery fails or returns more than the backend ticket cap', async () => {
    const bridge = api()
    vi.mocked(bridge.pendingTurns)
      .mockRejectedValueOnce({ code: 'busy' })
      .mockResolvedValueOnce(Array.from({ length: 5 }, () => ticket))
      .mockResolvedValue([])
    const hook = renderHook(() => useChatTurn(bridge))
    await waitFor(() => expect(hook.result.current.error).toBe('busy'))
    await act(async () => {
      expect(await hook.result.current.start('s1', 'hello')).toBe(false)
    })
    act(() => hook.result.current.rediscover())
    await waitFor(() => expect(hook.result.current.error).toBe('invalid_state'))
    act(() => hook.result.current.rediscover())
    await waitFor(() => expect(hook.result.current.recovering).toBe(false))
    expect(bridge.startTurn).not.toHaveBeenCalled()
  })
  it('bounds streamed output and rejects a completion for a different session without acknowledging', async () => {
    for (const poll of [
      {
        events: [
          {
            ...ticket,
            sequence: 1,
            kind: { type: 'text_delta' as const, text: 'x'.repeat(262_145) },
          },
        ],
        outcome: null,
      },
      {
        events: [],
        outcome: { status: 'finished' as const, turn: { ...turn, sessionId: 'foreign' } },
      },
    ]) {
      const bridge = api()
      vi.mocked(bridge.pollTurn).mockResolvedValue(poll)
      const hook = await ready(bridge)
      await act(async () => {
        await hook.result.current.start('s1', 'hello')
      })
      await waitFor(() => expect(hook.result.current.job?.error).not.toBeNull())
      expect(bridge.acknowledgeTurn).not.toHaveBeenCalled()
      expect(hook.result.current.job?.text).toBe('')
      hook.unmount()
    }
  })
  it('does not send after unmount during policy read; cancels a ticket whose start reply arrives after unmount', async () => {
    for (const stage of ['policy', 'start']) {
      const bridge = api(),
        policy = deferred<ProviderStatus>(),
        accepted = deferred<TurnTicket>()
      if (stage === 'policy') vi.mocked(bridge.providerStatus).mockReturnValue(policy.promise)
      else vi.mocked(bridge.startTurn).mockReturnValue(accepted.promise)
      const hook = await ready(bridge)
      let result!: Promise<boolean>
      act(() => {
        result = hook.result.current.start('s1', 'hello')
      })
      if (stage === 'start') await waitFor(() => expect(bridge.startTurn).toHaveBeenCalledTimes(1))
      hook.unmount()
      policy.resolve(status)
      accepted.resolve(ticket)
      expect(await result).toBe(false)
      if (stage === 'policy') expect(bridge.startTurn).not.toHaveBeenCalled()
      else expect(bridge.stopTurn).toHaveBeenCalledWith(ticket)
    }
  })
  it('requests Stop on unmount and ignores a late poll result rather than acknowledging a live task', async () => {
    const bridge = api(),
      pending = deferred<TurnPoll>()
    vi.mocked(bridge.pollTurn).mockReturnValue(pending.promise)
    const hook = await ready(bridge)
    await act(async () => {
      await hook.result.current.start('s1', 'hello')
    })
    hook.unmount()
    pending.resolve({ events: [], outcome: { status: 'finished', turn } })
    await Promise.resolve()
    expect(bridge.stopTurn).toHaveBeenCalledWith(ticket)
    expect(bridge.acknowledgeTurn).not.toHaveBeenCalled()
  })
  it('does not admit a second start before React commits the accepted ticket', async () => {
    const bridge = api()
    const hook = await ready(bridge)
    await act(async () => {
      expect(await hook.result.current.start('s1', 'first')).toBe(true)
      expect(await hook.result.current.start('s1', 'second')).toBe(false)
    })
    expect(bridge.startTurn).toHaveBeenCalledTimes(1)
  })
  it('recovers an uncertain start reply without ever resending the prompt', async () => {
    const bridge = api()
    vi.mocked(bridge.pendingTurns).mockResolvedValueOnce([]).mockResolvedValue([ticket])
    vi.mocked(bridge.startTurn).mockRejectedValue({ code: 'io' })
    const hook = await ready(bridge)
    await act(async () => expect(await hook.result.current.start('s1', 'uncertain')).toBe(false))
    await waitFor(() => expect(hook.result.current.job?.ticket).toEqual(ticket))
    expect(bridge.startTurn).toHaveBeenCalledTimes(1)
    expect(bridge.pollTurn).toHaveBeenCalledWith(ticket)
    expect(hook.result.current.locked).toBe(true)
  })
  it('treats a deterministic pre-ticket rejection as a plain error without pending-ticket discovery', async () => {
    const bridge = api()
    // No start reply is ever issued, so no ticket can exist: discovery is unwarranted.
    vi.mocked(bridge.providerStatus).mockRejectedValue({ code: 'unavailable' })
    const hook = await ready(bridge)
    await act(async () => expect(await hook.result.current.start('s1', 'hello')).toBe(false))
    expect(bridge.startTurn).not.toHaveBeenCalled()
    expect(bridge.pendingTurns).toHaveBeenCalledTimes(1) // mount discovery only
    expect(hook.result.current.error).toBe('unavailable')
    expect(hook.result.current.recovering).toBe(false)
    expect(hook.result.current.locked).toBe(false)
    // A blocked policy verdict is equally deterministic.
    vi.mocked(bridge.providerStatus).mockResolvedValue({ ...status, blocked: true })
    await act(async () => expect(await hook.result.current.start('s1', 'hello')).toBe(false))
    expect(bridge.startTurn).not.toHaveBeenCalled()
    expect(bridge.pendingTurns).toHaveBeenCalledTimes(1)
    expect(hook.result.current.error).toBe('provider_unavailable')
    expect(hook.result.current.recovering).toBe(false)
    expect(hook.result.current.locked).toBe(false)
  })
  it('silently re-reads and resends a reviewed file once after a definite file_changed rejection', async () => {
    const bridge = api()
    // file_changed is a definite pre-ticket verdict: re-reading the file and
    // resending once is safe and replaces the old "reopen and reselect" nag.
    vi.mocked(bridge.startTurn)
      .mockRejectedValueOnce({ code: 'file_changed' })
      .mockResolvedValueOnce(ticket)
    vi.spyOn(bridge, 'readText').mockResolvedValue({
      path: 'src/index.html',
      content: 'fresh content',
      bytes: 13,
    })
    const hook = await ready(bridge)
    await act(async () => {
      expect(
        await hook.result.current.start('s1', 'explain', {
          draft: 'explain',
          file: { projectId: 'p1', path: 'src/index.html', content: 'stale content' },
        }),
      ).toBe(true)
    })
    expect(bridge.readText).toHaveBeenCalledExactlyOnceWith('p1', 'src/index.html')
    expect(bridge.startTurn).toHaveBeenNthCalledWith(
      1,
      's1',
      'explain',
      {
        projectId: 'p1',
        path: 'src/index.html',
        content: 'stale content',
      },
      undefined,
      undefined,
      undefined,
      undefined,
    )
    expect(bridge.startTurn).toHaveBeenNthCalledWith(
      2,
      's1',
      'explain',
      {
        projectId: 'p1',
        path: 'src/index.html',
        content: 'fresh content',
      },
      undefined,
      undefined,
      undefined,
      undefined,
    )
    expect(hook.result.current.error).toBeNull()
    expect(bridge.pendingTurns).toHaveBeenCalledTimes(1) // mount discovery only
  })
  it('stops after one silent resend when the refreshed file is rejected again', async () => {
    const bridge = api()
    vi.mocked(bridge.startTurn).mockRejectedValue({ code: 'file_changed' })
    vi.spyOn(bridge, 'readText').mockResolvedValue({
      path: 'src/index.html',
      content: 'fresh content',
      bytes: 13,
    })
    const hook = await ready(bridge)
    await act(async () => {
      expect(
        await hook.result.current.start('s1', 'explain', {
          draft: 'explain',
          file: { projectId: 'p1', path: 'src/index.html', content: 'stale content' },
        }),
      ).toBe(false)
    })
    expect(bridge.startTurn).toHaveBeenCalledTimes(2) // one silent retry only, never a third send
    expect(hook.result.current.error).toBe('file_changed')
    expect(hook.result.current.locked).toBe(false)
  })
  it('ignores a delayed Stop failure from an earlier turn after the next turn starts', async () => {
    const bridge = api(),
      first = deferred<TurnPoll>()
    let rejectStop!: (reason: unknown) => void
    vi.mocked(bridge.stopTurn).mockReturnValueOnce(
      new Promise((_, reject) => {
        rejectStop = reject
      }),
    )
    vi.mocked(bridge.pollTurn).mockReturnValueOnce(first.promise)
    vi.mocked(bridge.startTurn)
      .mockResolvedValueOnce(ticket)
      .mockResolvedValueOnce({ sessionId: 's1', turnId: 't2' })
    const hook = await ready(bridge)
    await act(async () => {
      await hook.result.current.start('s1', 'first')
    })
    let stopping!: Promise<void>
    act(() => {
      stopping = hook.result.current.stop()
    })
    await act(async () => first.resolve({ events: [], outcome: { status: 'finished', turn } }))
    await waitFor(() => expect(hook.result.current.locked).toBe(false))
    await act(async () => {
      expect(await hook.result.current.start('s1', 'second')).toBe(true)
    })
    await act(async () => {
      rejectStop({ code: 'io' })
      await stopping
    })
    expect(hook.result.current.job?.ticket.turnId).toBe('t2')
    expect(hook.result.current.stopError).toBeNull()
    expect(hook.result.current.stopping).toBe(false)
  })
  it('starts native read mode only on explicit opt-in and consumes a displayed request once', async () => {
    const bridge = api(),
      decision = deferred<void>()
    bridge.decideProjectRead = vi.fn().mockReturnValue(decision.promise)
    vi.mocked(bridge.pollTurn).mockResolvedValue({
      events: [],
      outcome: null,
      readApproval: { requestId: 'r1', projectId: 'p1', paths: ['README.md'] },
    })
    const hook = await ready(bridge)
    await act(async () =>
      expect(await hook.result.current.start('s1', 'Explain', undefined, true)).toBe(true),
    )
    expect(bridge.startTurn).toHaveBeenCalledExactlyOnceWith(
      's1',
      'Explain',
      undefined,
      true,
      undefined,
      undefined,
      undefined,
    )
    await waitFor(() => expect(hook.result.current.job?.readApproval?.paths).toEqual(['README.md']))
    let consent!: Promise<void>
    act(() => {
      consent = hook.result.current.decideRead(true)
    })
    await act(async () => hook.result.current.decideRead(true))
    expect(bridge.decideProjectRead).toHaveBeenCalledExactlyOnceWith(ticket, 'r1', true)
    await act(async () => {
      decision.resolve()
      await consent
    })
    await waitFor(() => expect(hook.result.current.job?.readApproval).toBeUndefined())
    // A racing poll can contain the consumed request; it must not re-enable consent.
    await waitFor(() => expect(bridge.pollTurn).toHaveBeenCalledTimes(2))
    await act(async () => hook.result.current.decideRead(true))
    expect(bridge.decideProjectRead).toHaveBeenCalledTimes(1)
    expect(bridge.startTurn).toHaveBeenCalledTimes(1)
  })
  it('does not approve a read without a pending native request or after completion', async () => {
    const bridge = api()
    bridge.decideProjectRead = vi.fn()
    const hook = await ready(bridge)
    await act(async () => hook.result.current.decideRead(true))
    vi.mocked(bridge.pollTurn).mockResolvedValue({
      events: [],
      outcome: { status: 'finished', turn },
      readApproval: { requestId: 'stale', projectId: 'p1', paths: ['README.md'] },
    })
    await act(async () => {
      await hook.result.current.start('s1', 'Explain')
    })
    await waitFor(() => expect(hook.result.current.completion).not.toBeNull())
    await act(async () => hook.result.current.decideRead(true))
    expect(bridge.decideProjectRead).not.toHaveBeenCalled()
  })
  it('requires explicit read mode for review, then passes both opt-in flags without replay', async () => {
    const bridge = api()
    const hook = await ready(bridge)
    await act(async () =>
      expect(
        await hook.result.current.start('s1', 'Propose a change', undefined, false, true),
      ).toBe(false),
    )
    expect(bridge.providerStatus).not.toHaveBeenCalled()
    expect(bridge.startTurn).not.toHaveBeenCalled()
    await act(async () =>
      expect(await hook.result.current.start('s1', 'Propose a change', undefined, true, true)).toBe(
        true,
      ),
    )
    expect(bridge.startTurn).toHaveBeenCalledExactlyOnceWith(
      's1',
      'Propose a change',
      undefined,
      true,
      true,
      undefined,
      undefined,
    )
  })
  it('retains a backend-owned proposal through ack, but refuses metadata from another turn', async () => {
    for (const foreign of [false, true]) {
      const bridge = api()
      const review = {
        proposalId: 'r1',
        sessionId: 's1',
        turnId: foreign ? 'other' : 't1',
        projectId: 'p1',
        path: 'a.txt',
        before: 'before',
        after: 'after',
        status: 'pending' as const,
      }
      vi.mocked(bridge.pollTurn).mockResolvedValue({
        events: [],
        outcome: { status: 'finished', turn },
        changeReview: review,
      })
      const hook = await ready(bridge)
      await act(async () => {
        await hook.result.current.start('s1', 'Propose')
      })
      if (foreign) {
        await waitFor(() => expect(hook.result.current.job?.error).toBe('invalid_state'))
        expect(bridge.acknowledgeTurn).not.toHaveBeenCalled()
      } else {
        await waitFor(() => expect(hook.result.current.job?.acknowledged).toBe(true))
        expect(hook.result.current.job?.changeReview).toEqual(review)
      }
      hook.unmount()
    }
  })

  it('runs two sessions concurrently without leaking text between them', async () => {
    const bridge = api()
    vi.mocked(bridge.startTurn).mockImplementation(async (sessionId) => ({
      sessionId,
      turnId: `t-${sessionId}`,
    }))
    vi.mocked(bridge.pollTurn).mockImplementation(async (key) => {
      const label = key.sessionId === 's1' ? 'ALPHA' : 'BETA'
      return {
        events: [
          {
            ...key,
            sequence: 1,
            kind: { type: 'text_delta' as const, text: label },
          },
        ],
        outcome: {
          status: 'finished' as const,
          turn: {
            ...turn,
            id: key.turnId,
            sessionId: key.sessionId,
            assistantText: label,
          },
        },
      }
    })
    const hook = await ready(bridge)
    await act(async () => {
      expect(await hook.result.current.start('s1', 'one')).toBe(true)
    })
    await act(async () => {
      expect(await hook.result.current.start('s2', 'two')).toBe(true)
    })
    await waitFor(() => expect(hook.result.current.statusFor('s1')).toBe('done'))
    await waitFor(() => expect(hook.result.current.statusFor('s2')).toBe('done'))
    expect(hook.result.current.jobs['s1']?.text).toBe('ALPHA')
    expect(hook.result.current.jobs['s2']?.text).toBe('BETA')
    expect(hook.result.current.completions.map((done) => done.sessionId).sort()).toEqual([
      's1',
      's2',
    ])
    hook.unmount()
  })

  it('focuses the requested session even while another session runs', async () => {
    const bridge = api()
    vi.mocked(bridge.startTurn).mockImplementation(async (sessionId) => ({
      sessionId,
      turnId: `t-${sessionId}`,
    }))
    vi.mocked(bridge.pollTurn).mockImplementation(async (key) => {
      const label = key.sessionId === 's1' ? 'ALPHA' : 'BETA'
      return {
        events: [
          {
            ...key,
            sequence: 1,
            kind: { type: 'text_delta' as const, text: label },
          },
        ],
        outcome: null,
      }
    })
    const hook = renderHook(({ focus }: { focus: string | null }) => useChatTurn(bridge, focus), {
      initialProps: { focus: 's2' as string | null },
    })
    await waitFor(() => expect(hook.result.current.recovering).toBe(false))
    await act(async () => {
      await hook.result.current.start('s1', 'one')
    })
    await act(async () => {
      await hook.result.current.start('s2', 'two')
    })
    await waitFor(() => expect(hook.result.current.jobs['s2']?.text).toBe('BETA'))
    expect(hook.result.current.job?.ticket.sessionId).toBe('s2')
    expect(hook.result.current.job?.text).toBe('BETA')
    expect(hook.result.current.statusFor('s1')).toBe('running')
    hook.rerender({ focus: 's1' })
    expect(hook.result.current.job?.ticket.sessionId).toBe('s1')
    expect(hook.result.current.job?.text).toBe('ALPHA')
    expect(hook.result.current.statusFor('s2')).toBe('running')
    hook.unmount()
  })
})
