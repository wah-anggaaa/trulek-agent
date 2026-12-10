import { act, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import type { ActivityEntry } from '../../lib/contracts'
import { ActivityPanel } from './ProjectPanels'

const row: ActivityEntry = { id: 'event-1', timeMs: 1796900000000, operation: 'readText', ok: true }
function bridge() {
  return {
    ...createPreviewBridge(),
    environment: 'native' as const,
    getActivity: vi.fn().mockResolvedValue([row]),
    clearActivity: vi.fn().mockResolvedValue(undefined),
  }
}
function deferred<T>() {
  let resolve!: (value: T) => void
  const promise = new Promise<T>((done) => {
    resolve = done
  })
  return { promise, resolve }
}
describe('backend activity panel (injected IPC, not native storage)', () => {
  it('loads only when open, and reloads backend-owned history after remount', async () => {
    const api = bridge()
    const view = render(<ActivityPanel bridge={api} locale="en" active={false} />)
    expect(api.getActivity).not.toHaveBeenCalled()
    view.rerender(<ActivityPanel bridge={api} locale="en" active />)
    expect(await screen.findByText('readText')).toBeVisible()
    view.unmount()
    render(<ActivityPanel bridge={api} locale="en" active />)
    expect(await screen.findByText('readText')).toBeVisible()
    expect(api.getActivity).toHaveBeenCalledTimes(2)
    expect(api.clearActivity).not.toHaveBeenCalled()
  })
  it('does not erase rows on a failed clear or render native diagnostics', async () => {
    const api = bridge()
    api.clearActivity.mockRejectedValue({ code: 'storage', message: 'PRIVATE_PATH_SECRET' })
    render(<ActivityPanel bridge={api} locale="en" active />)
    await screen.findByText('readText')
    await userEvent.click(screen.getByRole('button', { name: 'Clear activity' }))
    expect(screen.getByText('readText')).toBeVisible()
    expect(screen.getByRole('alert')).toBeVisible()
    expect(document.body.textContent).not.toContain('PRIVATE_PATH_SECRET')
  })
  it('waits for clear acknowledgment, then reloads rather than inventing a successful local reset', async () => {
    const api = bridge()
    const pending = deferred<void>()
    api.clearActivity.mockReturnValue(pending.promise)
    render(<ActivityPanel bridge={api} locale="en" active />)
    await screen.findByText('readText')
    await userEvent.click(screen.getByRole('button', { name: 'Clear activity' }))
    expect(screen.getByText('readText')).toBeVisible()
    expect(screen.getByRole('button', { name: 'Clear activity' })).toBeDisabled()
    api.getActivity.mockResolvedValue([])
    await act(async () => {
      pending.resolve()
    })
    await waitFor(() => expect(api.getActivity).toHaveBeenCalledTimes(2))
    expect(await screen.findByText('No stored activity yet.')).toBeVisible()
    expect(api.clearActivity).toHaveBeenCalledTimes(1)
  })
  it('ignores stale history after changing bridge or hiding the panel', async () => {
    const api = bridge()
    const pending = deferred<ActivityEntry[]>()
    api.getActivity.mockReturnValue(pending.promise)
    const view = render(<ActivityPanel bridge={api} locale="en" active />)
    await waitFor(() => expect(api.getActivity).toHaveBeenCalledTimes(1))
    const next = bridge()
    next.getActivity.mockResolvedValue([{ ...row, id: 'next', operation: 'terminalClose' }])
    view.rerender(<ActivityPanel bridge={next} locale="en" active />)
    expect(await screen.findByText('terminalClose')).toBeVisible()
    await act(async () => {
      pending.resolve([row])
    })
    expect(screen.queryByText('readText')).not.toBeInTheDocument()
  })
  it.each([{ rows: Array.from({ length: 101 }, () => row) }, { rows: [{ ...row, timeMs: NaN }] }])(
    'rejects oversized or malformed backend rows without crashing',
    async ({ rows }) => {
      const api = bridge()
      api.getActivity.mockResolvedValue(rows)
      render(<ActivityPanel bridge={api} locale="en" active />)
      expect(await screen.findByRole('alert')).toBeVisible()
      expect(screen.queryByText('readText')).not.toBeInTheDocument()
    },
  )
})
