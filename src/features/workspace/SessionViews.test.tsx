import { act, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { TurnActivity } from './SessionViews'
import { createPreviewBridge } from '../../lib/preview'
import type { ChatTurnState } from './useChatTurn'
import type { Turn } from '../../lib/contracts'

const ticket = { sessionId: 's1', turnId: 't1' }
const turn: Turn = {
  id: 't1',
  sessionId: 's1',
  ordinal: 1,
  userText: 'unit test input',
  assistantText: 'authoritative persisted output',
  state: 'completed',
  errorCode: null,
}
function chatState(
  job: {
    ticket: typeof ticket
    input: string
    text: string
    sequence: number
    outcome: { status: 'finished'; turn: Turn } | null
    acknowledged: boolean
    error: null
    startedAt: number
  } | null,
): ChatTurnState {
  return {
    job,
    starting: false,
    recovering: false,
    error: null,
    stopError: null,
    stopRequested: false,
    stopping: false,
    deciding: false,
    decideRead: vi.fn(),
    review: null,
    reviewBusy: false,
    runDemoReview: vi.fn(),
    start: vi.fn(),
    stop: vi.fn(),
    retry: vi.fn(),
    rediscover: vi.fn(),
    active: !!job && !job.outcome,
    locked: false,
    completion: job?.outcome?.status === 'finished' ? job.outcome.turn : null,
  } as ChatTurnState
}

describe('live turn motion state', () => {
  afterEach(() => {
    vi.useRealTimers()
  })

  it('shows the thinking status with a live elapsed timer before the first text', () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval', 'Date'] })
    const chat = chatState({
      ticket,
      input: 'halo',
      text: '',
      sequence: 0,
      outcome: null,
      acknowledged: false,
      error: null,
      startedAt: Date.now(),
    })
    const { container } = render(
      <TurnActivity bridge={createPreviewBridge()} chat={chat} locale="id" sessionId="s1" />,
    )
    expect(screen.getByRole('status')).toHaveTextContent('Berpikir…')
    expect(screen.getByRole('status')).toHaveTextContent('0s')
    expect(container.querySelectorAll('.chat-working i')).toHaveLength(3)
    act(() => {
      vi.advanceTimersByTime(65_000)
    })
    expect(screen.getByRole('status')).toHaveTextContent('1m 05s')
  })

  it('switches to the writing status while text streams', () => {
    const chat = chatState({
      ticket,
      input: 'halo',
      text: 'Halo dunia',
      sequence: 1,
      outcome: null,
      acknowledged: false,
      error: null,
      startedAt: Date.now(),
    })
    render(<TurnActivity bridge={createPreviewBridge()} chat={chat} locale="id" sessionId="s1" />)
    expect(screen.getByRole('status')).toHaveTextContent('Menulis…')
    expect(screen.queryByText('Berpikir…')).not.toBeInTheDocument()
  })

  it('labels a completed turn and hides the live indicator', () => {
    const chat = chatState({
      ticket,
      input: 'halo',
      text: turn.assistantText,
      sequence: 2,
      outcome: { status: 'finished', turn },
      acknowledged: true,
      error: null,
      startedAt: Date.now(),
    })
    render(<TurnActivity bridge={createPreviewBridge()} chat={chat} locale="id" sessionId="s1" />)
    expect(screen.getByText('Selesai')).toBeVisible()
    expect(screen.queryByText(/Berpikir|Menulis/)).not.toBeInTheDocument()
    expect(screen.queryByText(/\d+s/)).not.toBeInTheDocument()
  })
})
