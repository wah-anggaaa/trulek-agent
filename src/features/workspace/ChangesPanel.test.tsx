import { act, render, screen, waitFor } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import type { ProjectChanges } from '../../lib/contracts'
import { ChangesPanel } from './ProjectPanels'

const first = { id: 'p1', name: 'First', path: '/synthetic/first' }
const second = { id: 'p2', name: 'Second', path: '/synthetic/second' }
const changes: ProjectChanges = {
  status: 'FIRST_PROJECT_STATUS',
  diff: 'FIRST_PROJECT_DIFF',
  diffUnavailable: false,
}
function deferred() {
  let resolve!: (value: ProjectChanges) => void
  const promise = new Promise<ProjectChanges>((done) => {
    resolve = done
  })
  return { promise, resolve }
}
describe('Git changes ownership (injected IPC, not Git execution)', () => {
  it('clears the previous project diff immediately when no project is selected', async () => {
    const bridge = { ...createPreviewBridge(), projectChanges: vi.fn().mockResolvedValue(changes) }
    const view = render(<ChangesPanel bridge={bridge} project={first} locale="en" active />)
    expect(await screen.findByText('FIRST_PROJECT_DIFF')).toBeVisible()
    view.rerender(<ChangesPanel bridge={bridge} project={null} locale="en" active />)
    expect(screen.queryByText('FIRST_PROJECT_DIFF')).not.toBeInTheDocument()
    expect(screen.queryByText('FIRST_PROJECT_STATUS')).not.toBeInTheDocument()
    expect(bridge.projectChanges).toHaveBeenCalledTimes(1)
  })
  it('does not show the previous project diff while hidden under a new selection', async () => {
    const bridge = { ...createPreviewBridge(), projectChanges: vi.fn().mockResolvedValue(changes) }
    const view = render(<ChangesPanel bridge={bridge} project={first} locale="en" active />)
    await screen.findByText('FIRST_PROJECT_DIFF')
    view.rerender(<ChangesPanel bridge={bridge} project={second} locale="en" active={false} />)
    expect(screen.queryByText('FIRST_PROJECT_DIFF')).not.toBeInTheDocument()
    expect(bridge.projectChanges).toHaveBeenCalledTimes(1)
  })
  it('ignores a late response after switching away and back', async () => {
    const old = deferred(),
      next = deferred()
    const bridge = {
      ...createPreviewBridge(),
      projectChanges: vi.fn().mockReturnValueOnce(old.promise).mockReturnValueOnce(next.promise),
    }
    const view = render(<ChangesPanel bridge={bridge} project={first} locale="en" active />)
    await waitFor(() => expect(bridge.projectChanges).toHaveBeenCalledTimes(1))
    view.rerender(<ChangesPanel bridge={bridge} project={null} locale="en" active />)
    view.rerender(<ChangesPanel bridge={bridge} project={first} locale="en" active />)
    await waitFor(() => expect(bridge.projectChanges).toHaveBeenCalledTimes(2))
    await act(async () => old.resolve(changes))
    expect(screen.queryByText('FIRST_PROJECT_DIFF')).not.toBeInTheDocument()
    await act(async () => next.resolve({ ...changes, diff: 'CURRENT_DIFF' }))
    expect(await screen.findByText('CURRENT_DIFF')).toBeVisible()
  })
})
