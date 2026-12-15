import { act, fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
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
    jobs: job ? { [job.ticket.sessionId]: job } : {},
    focusSessionId: job?.ticket.sessionId ?? null,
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
    statusFor: vi.fn(),
    completions: [],
    drainCompletions: vi.fn(),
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
    expect(container.querySelector('.turn-timer')).toHaveTextContent('0s')
    expect(container.querySelectorAll('.chat-working i')).toHaveLength(3)
    act(() => {
      vi.advanceTimersByTime(65_000)
    })
    expect(container.querySelector('.turn-timer')).toHaveTextContent('1m 05s')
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

  it('expands and collapses the activity details on click', async () => {
    const user = userEvent.setup()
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
    const { container } = render(
      <TurnActivity bridge={createPreviewBridge()} chat={chat} locale="id" sessionId="s1" />,
    )
    const toggle = screen.getByRole('button', { name: 'Detail aktivitas' })
    expect(toggle).toHaveAttribute('aria-expanded', 'false')
    expect(container.querySelector('.turn-activity-body')?.hasAttribute('data-open')).toBe(false)
    await user.click(toggle)
    expect(toggle).toHaveAttribute('aria-expanded', 'true')
    expect(container.querySelector('.turn-activity-body')?.hasAttribute('data-open')).toBe(true)
    expect(screen.getByText('Dimulai')).toBeVisible()
    expect(screen.getByText('Bekerja')).toBeVisible()
    expect(container.querySelector('.turn-activity-rows')).toHaveTextContent('10')
    await user.click(toggle)
    expect(toggle).toHaveAttribute('aria-expanded', 'false')
  })

  it('confirms a copy with a drawn check and reverts after two seconds', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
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
    const copy = screen.getByRole('button', { name: 'Salin pesan' })
    await act(async () => {
      fireEvent.click(copy)
    })
    expect(screen.getByRole('button', { name: 'Tersalin' })).toBeInTheDocument()
    expect(document.querySelector('.copy-check')).toBeInTheDocument()
    act(() => {
      vi.advanceTimersByTime(2_100)
    })
    expect(screen.getByRole('button', { name: 'Salin pesan' })).toBeInTheDocument()
  })

  it('labels a completed turn and freezes the activity card', () => {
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
    const { container } = render(
      <TurnActivity bridge={createPreviewBridge()} chat={chat} locale="id" sessionId="s1" />,
    )
    expect(container.querySelector('.turn-live-label')).toHaveTextContent('Selesai')
    expect(screen.queryByText(/Berpikir|Menulis/)).not.toBeInTheDocument()
    expect(container.querySelectorAll('.turn-phases li[data-state="done"]')).toHaveLength(3)
  })
})
