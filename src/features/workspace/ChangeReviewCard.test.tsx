import { act, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import type { ApplyRequest, ChangeReview } from '../../lib/contracts'
import { ChangeReviewCard } from './ChangeReviewCard'

const ticket = { sessionId: 's1', turnId: 't1' }
const review: ChangeReview = {
  ...ticket,
  proposalId: 'proposal-1',
  projectId: 'p1',
  path: 'a.txt',
  before: 'before',
  after: 'after',
  status: 'pending',
}
function bridge() {
  return {
    ...createPreviewBridge(),
    environment: 'native' as const,
    getChangeReview: vi.fn().mockResolvedValue(review),
    decideChangeReview: vi.fn().mockImplementation(async (_ticket, _id, accept: boolean) => ({
      ...review,
      status: accept ? 'accepted' : 'rejected',
    })),
    preflightChangeReview: vi
      .fn()
      .mockResolvedValue({ ...review, currentBytes: 6, proposedBytes: 5 }),
    requestChangeApply: vi.fn().mockResolvedValue({ ...review, requestId: 'apply-1' }),
    decideChangeApply: vi
      .fn()
      .mockImplementation(async (request: ApplyRequest, approve: boolean) => ({
        ...request,
        applied: approve,
      })),
  }
}
function deferred<T>() {
  let resolve!: (value: T) => void
  const promise = new Promise<T>((done) => {
    resolve = done
  })
  return { promise, resolve }
}
describe('backend-owned review decisions (injected IPC, no file writes)', () => {
  it('loads only after explicit request and displays the backend replacement', async () => {
    const api = bridge()
    render(<ChangeReviewCard bridge={api} ticket={ticket} locale="en" />)
    expect(api.getChangeReview).not.toHaveBeenCalled()
    await userEvent.click(screen.getByRole('button', { name: 'Check stored proposal' }))
    expect(await screen.findByText('a.txt')).toBeVisible()
    expect(screen.getByText(/--- before/)).toHaveTextContent('+++ after')
    expect(api.getChangeReview).toHaveBeenCalledExactlyOnceWith(ticket)
    expect(api.decideChangeReview).not.toHaveBeenCalled()
  })
  it.each([true, false])(
    'consumes one acknowledged review decision without implying Apply (accept=%s)',
    async (accept) => {
      const api = bridge()
      render(<ChangeReviewCard bridge={api} ticket={ticket} locale="en" initial={review} />)
      await userEvent.click(
        screen.getByRole('button', {
          name: accept ? 'Accept proposal (not Apply)' : 'Reject proposal',
        }),
      )
      expect(
        await screen.findByText(
          accept
            ? 'Proposal accepted for review. No file was written.'
            : 'Proposal rejected. No file was written.',
        ),
      ).toBeVisible()
      expect(api.decideChangeReview).toHaveBeenCalledExactlyOnceWith(ticket, 'proposal-1', accept)
      expect(
        screen.queryByRole('button', { name: 'Accept proposal (not Apply)' }),
      ).not.toBeInTheDocument()
      expect(screen.queryByRole('button', { name: 'Reject proposal' })).not.toBeInTheDocument()
    },
  )
  it('does not replay a lost decision reply; explicit readback reconciles the consumed state', async () => {
    const api = bridge()
    api.decideChangeReview.mockRejectedValue({ code: 'io', message: 'PRIVATE_NATIVE_DETAIL' })
    api.getChangeReview.mockResolvedValue({ ...review, status: 'accepted' })
    render(<ChangeReviewCard bridge={api} ticket={ticket} locale="en" initial={review} />)
    await userEvent.click(screen.getByRole('button', { name: 'Accept proposal (not Apply)' }))
    expect(await screen.findByText(/Decision outcome is unknown/)).toBeVisible()
    expect(screen.getByRole('button', { name: 'Accept proposal (not Apply)' })).toBeDisabled()
    expect(document.body.textContent).not.toContain('PRIVATE_NATIVE_DETAIL')
    expect(
      screen.queryByText('Proposal accepted for review. No file was written.'),
    ).not.toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Check stored proposal' }))
    expect(
      await screen.findByText('Proposal accepted for review. No file was written.'),
    ).toBeVisible()
    expect(api.decideChangeReview).toHaveBeenCalledTimes(1)
  })
  it('shows expired/evicted/restarted proposals as unavailable, not accepted', async () => {
    const api = bridge()
    api.getChangeReview.mockResolvedValue(null)
    render(<ChangeReviewCard bridge={api} ticket={ticket} locale="en" initial={review} />)
    await userEvent.click(screen.getByRole('button', { name: 'Check stored proposal' }))
    expect(await screen.findByText(/Proposal unavailable/)).toBeVisible()
    expect(
      screen.queryByRole('button', { name: 'Accept proposal (not Apply)' }),
    ).not.toBeInTheDocument()
    expect(api.decideChangeReview).not.toHaveBeenCalled()
  })
  it('ignores a late readback after changing tickets', async () => {
    const api = bridge(),
      old = deferred<ChangeReview>()
    api.getChangeReview
      .mockReturnValueOnce(old.promise)
      .mockResolvedValue({ ...review, turnId: 't2', path: 'new.txt' })
    const view = render(<ChangeReviewCard bridge={api} ticket={ticket} locale="en" />)
    await userEvent.click(screen.getByRole('button', { name: 'Check stored proposal' }))
    view.rerender(
      <ChangeReviewCard bridge={api} ticket={{ sessionId: 's1', turnId: 't2' }} locale="en" />,
    )
    await userEvent.click(screen.getByRole('button', { name: 'Check stored proposal' }))
    expect(await screen.findByText('new.txt')).toBeVisible()
    await act(async () => old.resolve(review))
    expect(screen.queryByText('a.txt')).not.toBeInTheDocument()
    expect(screen.getByText('new.txt')).toBeVisible()
  })
  it('keeps decisions disabled until the completed turn is acknowledged', async () => {
    const api = bridge()
    const view = render(
      <ChangeReviewCard bridge={api} ticket={ticket} locale="en" initial={review} ready={false} />,
    )
    expect(screen.getByRole('button', { name: 'Accept proposal (not Apply)' })).toBeDisabled()
    expect(api.decideChangeReview).not.toHaveBeenCalled()
    view.rerender(
      <ChangeReviewCard bridge={api} ticket={ticket} locale="en" initial={review} ready />,
    )
    expect(screen.getByRole('button', { name: 'Accept proposal (not Apply)' })).toBeEnabled()
  })
  it('rejects foreign metadata and a mismatched decision acknowledgment', async () => {
    const api = bridge()
    api.getChangeReview.mockResolvedValue({ ...review, turnId: 'foreign' })
    render(<ChangeReviewCard bridge={api} ticket={ticket} locale="en" initial={review} />)
    await userEvent.click(screen.getByRole('button', { name: 'Check stored proposal' }))
    expect(await screen.findByRole('alert')).toBeVisible()
    api.decideChangeReview.mockResolvedValue({
      ...review,
      proposalId: 'foreign',
      status: 'accepted',
    })
    await userEvent.click(screen.getByRole('button', { name: 'Accept proposal (not Apply)' }))
    expect(await screen.findByText(/Decision outcome is unknown/)).toBeVisible()
    expect(
      screen.queryByText('Proposal accepted for review. No file was written.'),
    ).not.toBeInTheDocument()
  })
  it('preflights only an accepted proposal after explicit re-read, without implying Apply', async () => {
    const api = {
      ...bridge(),
      preflightChangeReview: vi
        .fn()
        .mockResolvedValue({ ...review, currentBytes: 7, proposedBytes: 6 }),
    }
    const view = render(
      <ChangeReviewCard bridge={api} ticket={ticket} locale="en" initial={review} />,
    )
    expect(
      screen.queryByRole('button', { name: 'Recheck snapshot (read-only)' }),
    ).not.toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Accept proposal (not Apply)' }))
    expect(api.preflightChangeReview).not.toHaveBeenCalled()
    await userEvent.click(screen.getByRole('button', { name: 'Recheck snapshot (read-only)' }))
    expect(await screen.findByText(/Snapshot matched at check time/)).toBeVisible()
    expect(api.preflightChangeReview).toHaveBeenCalledExactlyOnceWith(ticket, review.proposalId)
    expect(screen.queryByRole('button', { name: /^Apply$/ })).not.toBeInTheDocument()
    view.unmount()
  })
  it('clears stale preflight success when a later check detects drift', async () => {
    const api = {
      ...bridge(),
      preflightChangeReview: vi
        .fn()
        .mockResolvedValueOnce({ ...review, currentBytes: 7, proposedBytes: 6 })
        .mockRejectedValueOnce({ code: 'file_changed', message: 'PRIVATE' }),
    }
    render(
      <ChangeReviewCard
        bridge={api}
        ticket={ticket}
        locale="en"
        initial={{ ...review, status: 'accepted' }}
      />,
    )
    await userEvent.click(screen.getByRole('button', { name: 'Recheck snapshot (read-only)' }))
    expect(await screen.findByText(/Snapshot matched at check time/)).toBeVisible()
    await userEvent.click(screen.getByRole('button', { name: 'Recheck snapshot (read-only)' }))
    expect(await screen.findByRole('alert')).toBeVisible()
    expect(screen.queryByText(/Snapshot matched at check time/)).not.toBeInTheDocument()
    expect(document.body.textContent).not.toContain('PRIVATE')
    expect(api.decideChangeReview).not.toHaveBeenCalled()
  })
  it('requires a fresh Apply request and a separate explicit write confirmation', async () => {
    const api = bridge()
    render(
      <ChangeReviewCard
        bridge={api}
        ticket={ticket}
        locale="en"
        initial={{ ...review, status: 'accepted' }}
      />,
    )
    expect(screen.queryByRole('button', { name: /Request one-time Apply/ })).not.toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Recheck snapshot (read-only)' }))
    await userEvent.click(screen.getByRole('button', { name: 'Request one-time Apply permission' }))
    expect(api.requestChangeApply).toHaveBeenCalledExactlyOnceWith(ticket, review.proposalId)
    expect(
      await screen.findByRole('button', { name: /Confirm and write this file: a.txt/ }),
    ).toBeVisible()
    expect(api.decideChangeApply).not.toHaveBeenCalled()
    await userEvent.click(
      screen.getByRole('button', { name: /Confirm and write this file: a.txt/ }),
    )
    expect(
      await screen.findByText('File replaced. Review the change in the Git panel.'),
    ).toBeVisible()
    expect(api.decideChangeApply).toHaveBeenCalledExactlyOnceWith(
      { ...review, requestId: 'apply-1' },
      true,
    )
  })
  it('never replays a final Apply decision after an uncertain response', async () => {
    const api = bridge()
    api.decideChangeApply.mockRejectedValue({ code: 'io', message: 'PRIVATE' })
    render(
      <ChangeReviewCard
        bridge={api}
        ticket={ticket}
        locale="en"
        initial={{ ...review, status: 'accepted' }}
      />,
    )
    await userEvent.click(screen.getByRole('button', { name: 'Recheck snapshot (read-only)' }))
    await userEvent.click(screen.getByRole('button', { name: 'Request one-time Apply permission' }))
    await userEvent.click(
      await screen.findByRole('button', { name: /Confirm and write this file/ }),
    )
    expect(await screen.findByText(/Apply outcome is unknown/)).toBeVisible()
    expect(api.decideChangeApply).toHaveBeenCalledTimes(1)
    expect(document.body.textContent).not.toContain('PRIVATE')
    expect(screen.queryByRole('button', { name: /Confirm and write/ })).not.toBeInTheDocument()
  })
  it.each([
    { ...review, turnId: 'foreign', currentBytes: 7, proposedBytes: 6 },
    { ...review, currentBytes: 16385, proposedBytes: 6 },
  ])('rejects invalid preflight metadata %#', async (result) => {
    const api = { ...bridge(), preflightChangeReview: vi.fn().mockResolvedValue(result) }
    render(
      <ChangeReviewCard
        bridge={api}
        ticket={ticket}
        locale="en"
        initial={{ ...review, status: 'accepted' }}
      />,
    )
    await userEvent.click(screen.getByRole('button', { name: 'Recheck snapshot (read-only)' }))
    expect(await screen.findByRole('alert')).toBeVisible()
    expect(screen.queryByText(/Snapshot matched at check time/)).not.toBeInTheDocument()
  })
})
