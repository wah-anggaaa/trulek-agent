import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import type { Project } from '../../lib/contracts'
import { GitActions } from './ProjectPanels'

const project: Project = { id: 'demo', name: 'Demo', path: 'demo' }

function bridge() {
  return {
    ...createPreviewBridge(),
    environment: 'native' as const,
    gitBranch: vi.fn().mockResolvedValue(undefined),
    gitCommit: vi.fn().mockResolvedValue('abc1234'),
    gitPush: vi.fn().mockResolvedValue(undefined),
    prCreate: vi.fn().mockResolvedValue('https://github.com/o/r/pull/7'),
  }
}

describe('git actions panel (injected IPC, not real remotes)', () => {
  it('rejects an empty commit message and commits with a real one', async () => {
    const api = bridge()
    const user = userEvent.setup()
    render(<GitActions bridge={api} project={project} locale="en" />)
    const commit = screen.getByRole('button', { name: 'Create commit' })
    expect(commit).toBeDisabled()
    await user.type(screen.getByRole('textbox', { name: 'Commit message' }), 'perbarui notes')
    expect(commit).toBeEnabled()
    await user.click(commit)
    await waitFor(() => expect(api.gitCommit).toHaveBeenCalledWith('demo', 'perbarui notes'))
    expect(await screen.findByText('Commit created: abc1234')).toBeVisible()
  })

  it('creates a branch and opens a PR through the wired bridge', async () => {
    const api = bridge()
    const user = userEvent.setup()
    render(<GitActions bridge={api} project={project} locale="en" />)
    await user.type(screen.getByRole('textbox', { name: 'Branch name' }), 'fitur/baru')
    await user.click(screen.getByRole('button', { name: 'Create branch' }))
    await waitFor(() => expect(api.gitBranch).toHaveBeenCalledWith('demo', 'fitur/baru'))
    expect(await screen.findByText('Branch created.')).toBeVisible()
    await user.type(screen.getByRole('textbox', { name: 'PR title' }), 'Fitur baru')
    await user.click(screen.getByRole('button', { name: 'Open PR' }))
    await waitFor(() => expect(api.prCreate).toHaveBeenCalledWith('demo', 'Fitur baru', '', ''))
    expect(await screen.findByText('PR opened: https://github.com/o/r/pull/7')).toBeVisible()
  })

  it('surfaces a clear git_failed message', async () => {
    const api = bridge()
    api.gitPush.mockRejectedValue({ code: 'git_failed' })
    const user = userEvent.setup()
    render(<GitActions bridge={api} project={project} locale="en" />)
    await user.click(screen.getByRole('button', { name: 'Push to origin' }))
    const alert = await screen.findByRole('alert')
    expect(alert).toHaveTextContent('The Git operation failed.')
  })
})
