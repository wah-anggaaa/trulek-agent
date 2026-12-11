import { act, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import { PreviewPanel } from './ProjectPanels'

const first = { id: 'p1', name: 'First', path: '/synthetic/first' }
const second = { id: 'p2', name: 'Second', path: '/synthetic/second' }
function deferred() {
  let resolve!: () => void
  let reject!: (cause: unknown) => void
  const promise = new Promise<void>((yes, no) => {
    resolve = yes
    reject = no
  })
  return { promise, resolve, reject }
}
function bridge() {
  return {
    ...createPreviewBridge(),
    environment: 'native' as const,
    openProjectPreview: vi.fn().mockResolvedValue(undefined),
  }
}

describe('preview request ownership (injected IPC, not native windows)', () => {
  it('clears success when the selected project changes', async () => {
    const api = bridge()
    const view = render(
      <PreviewPanel bridge={api} project={first} file={null} locale="en" active />,
    )
    await userEvent.click(screen.getByRole('button', { name: 'Open app preview' }))
    expect(await screen.findByText('Preview window opened.')).toBeVisible()
    view.rerender(<PreviewPanel bridge={api} project={second} file={null} locale="en" active />)
    expect(screen.queryByText('Preview window opened.')).not.toBeInTheDocument()
    expect(api.openProjectPreview).toHaveBeenCalledExactlyOnceWith('p1', 5173)
  })

  it.each(['success', 'failure'] as const)(
    'does not let an old %s response overwrite the new project request',
    async (outcome) => {
      const api = bridge(),
        old = deferred(),
        next = deferred()
      api.openProjectPreview.mockReturnValueOnce(old.promise).mockReturnValueOnce(next.promise)
      const view = render(
        <PreviewPanel bridge={api} project={first} file={null} locale="en" active />,
      )
      await userEvent.click(screen.getByRole('button', { name: 'Open app preview' }))
      view.rerender(<PreviewPanel bridge={api} project={second} file={null} locale="en" active />)
      const open = screen.getByRole('button', { name: 'Open app preview' })
      expect(open).toBeEnabled()
      await userEvent.click(open)
      expect(open).toBeDisabled()
      await act(async () => {
        if (outcome === 'success') old.resolve()
        else old.reject({ code: 'io', message: 'PRIVATE_NATIVE_DETAIL' })
      })
      expect(open).toBeDisabled()
      expect(screen.queryByText('Preview window opened.')).not.toBeInTheDocument()
      expect(screen.queryByRole('alert')).not.toBeInTheDocument()
      await act(async () => next.resolve())
      await waitFor(() => expect(open).toBeEnabled())
      expect(screen.getByText('Preview window opened.')).toBeVisible()
      expect(api.openProjectPreview.mock.calls).toEqual([
        ['p1', 5173],
        ['p2', 5173],
      ])
    },
  )

  it('does not restore a previous success after switching away and back', async () => {
    const api = bridge(),
      old = deferred()
    api.openProjectPreview.mockReturnValueOnce(old.promise)
    const view = render(
      <PreviewPanel bridge={api} project={first} file={null} locale="en" active />,
    )
    await userEvent.click(screen.getByRole('button', { name: 'Open app preview' }))
    view.rerender(<PreviewPanel bridge={api} project={null} file={null} locale="en" active />)
    view.rerender(<PreviewPanel bridge={api} project={first} file={null} locale="en" active />)
    await act(async () => old.resolve())
    expect(screen.queryByText('Preview window opened.')).not.toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Open app preview' })).toBeEnabled()
    expect(api.openProjectPreview).toHaveBeenCalledTimes(1)
  })
})
