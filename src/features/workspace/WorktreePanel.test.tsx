import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import type { Project, WorktreeInfo } from '../../lib/contracts'
import { WorktreePanel } from './ProjectPanels'

const project: Project = { id: 'demo', name: 'Demo', path: 'demo' }

const rows: WorktreeInfo[] = [
  {
    name: 'review',
    path: '/data/worktrees/key/review',
    branch: 'trulek/review',
    head: 'abc123456789',
  },
]

function bridge() {
  return {
    ...createPreviewBridge(),
    environment: 'native' as const,
    worktreeList: vi.fn().mockResolvedValue(rows),
    worktreeAdd: vi.fn().mockResolvedValue({
      name: 'baru',
      path: '/data/worktrees/key/baru',
      branch: 'trulek/baru',
      head: 'def123456789',
    }),
    worktreeOpen: vi.fn().mockResolvedValue({
      id: 'wt-baru',
      name: 'baru',
      path: '/data/worktrees/key/baru',
    }),
    worktreeRemove: vi.fn().mockResolvedValue(undefined),
  }
}

describe('worktree panel (injected IPC, not native git)', () => {
  it('lists managed worktrees and creates one', async () => {
    const api = bridge()
    const user = userEvent.setup()
    render(
      <WorktreePanel bridge={api} project={project} locale="en" active onOpenProject={vi.fn()} />,
    )
    const items = await screen.findAllByRole('listitem')
    expect(items).toHaveLength(1)
    expect(items[0]).toHaveTextContent('trulek/review')
    await user.type(screen.getByRole('textbox', { name: 'Worktree name' }), 'baru')
    await user.click(screen.getByRole('button', { name: 'Create worktree' }))
    await waitFor(() => expect(api.worktreeAdd).toHaveBeenCalledWith('demo', 'baru'))
    expect(await screen.findByText('baru')).toBeVisible()
  })

  it('opens a worktree as a project and removes another', async () => {
    const api = bridge()
    const onOpenProject = vi.fn()
    const user = userEvent.setup()
    render(
      <WorktreePanel
        bridge={api}
        project={project}
        locale="en"
        active
        onOpenProject={onOpenProject}
      />,
    )
    await screen.findAllByRole('listitem')
    await user.click(screen.getByRole('button', { name: 'Open as project' }))
    await waitFor(() => expect(api.worktreeOpen).toHaveBeenCalledWith('demo', 'review'))
    await waitFor(() =>
      expect(onOpenProject).toHaveBeenCalledWith({
        id: 'wt-baru',
        name: 'baru',
        path: '/data/worktrees/key/baru',
      }),
    )
    await user.click(screen.getByRole('button', { name: 'Remove' }))
    await waitFor(() => expect(api.worktreeRemove).toHaveBeenCalledWith('demo', 'review'))
    await waitFor(() => expect(screen.queryAllByRole('listitem')).toHaveLength(0))
    expect(screen.getByText('No worktrees for this project yet.')).toBeVisible()
  })

  it('surfaces the stable git-required message for non-git folders', async () => {
    const api = bridge()
    api.worktreeList.mockRejectedValue({ code: 'git_required' })
    render(
      <WorktreePanel bridge={api} project={project} locale="en" active onOpenProject={vi.fn()} />,
    )
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'This feature needs Git in the project folder.',
    )
  })

  it('loads only when active', async () => {
    const api = bridge()
    const view = render(
      <WorktreePanel
        bridge={api}
        project={project}
        locale="en"
        active={false}
        onOpenProject={vi.fn()}
      />,
    )
    expect(api.worktreeList).not.toHaveBeenCalled()
    view.rerender(
      <WorktreePanel bridge={api} project={project} locale="en" active onOpenProject={vi.fn()} />,
    )
    await waitFor(() => expect(api.worktreeList).toHaveBeenCalledWith('demo'))
  })
})
