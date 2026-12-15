import { act, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import type { DiffComment, ProjectChanges } from '../../lib/contracts'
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
  it('anchors a new comment to the clicked diff line and reports it upward', async () => {
    const diff = ['--- a/notes.txt', '+++ b/notes.txt', '@@ -1,1 +1,1 @@', '+isi baru'].join('\n')
    const bridge = {
      ...createPreviewBridge(),
      projectChanges: vi.fn().mockResolvedValue({ status: '', diff, diffUnavailable: false }),
    }
    const onAddComment = vi.fn()
    const user = userEvent.setup()
    render(
      <ChangesPanel
        bridge={bridge}
        project={first}
        locale="en"
        active
        comments={[]}
        onAddComment={onAddComment}
      />,
    )
    await user.click(await screen.findByRole('button', { name: '+isi baru' }))
    await user.type(screen.getByRole('textbox', { name: 'Comment for this line' }), 'shorten this')
    await user.click(screen.getByRole('button', { name: 'Add comment' }))
    expect(onAddComment).toHaveBeenCalledWith(
      expect.objectContaining({
        diffLine: 3,
        path: 'notes.txt',
        line: 1,
        source: '+isi baru',
        text: 'shorten this',
      }),
    )
  })
  it('shows comments under their line and removes one on request', async () => {
    const diff = ['--- a/notes.txt', '+++ b/notes.txt', '@@ -1,1 +1,1 @@', '+isi baru'].join('\n')
    const bridge = {
      ...createPreviewBridge(),
      projectChanges: vi.fn().mockResolvedValue({ status: '', diff, diffUnavailable: false }),
    }
    const comment: DiffComment = {
      id: 'c1',
      diffLine: 3,
      path: 'notes.txt',
      line: 1,
      source: '+isi baru',
      text: 'shorten this',
    }
    const onRemoveComment = vi.fn()
    const user = userEvent.setup()
    render(
      <ChangesPanel
        bridge={bridge}
        project={first}
        locale="en"
        active
        comments={[comment]}
        onRemoveComment={onRemoveComment}
      />,
    )
    expect(await screen.findByText('shorten this')).toBeVisible()
    await user.click(screen.getByRole('button', { name: 'Remove comment' }))
    expect(onRemoveComment).toHaveBeenCalledWith('c1')
  })
})
