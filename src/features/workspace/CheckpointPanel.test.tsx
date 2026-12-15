import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import type { CheckpointSnapshot, Project } from '../../lib/contracts'
import { CheckpointPanel } from './ProjectPanels'

const project: Project = { id: 'demo', name: 'Demo', path: 'demo' }

const snapshots: CheckpointSnapshot[] = [
  { id: 'bbbbbbb', label: 'Apply notes.txt', timeMs: 1796900001000 },
  { id: 'aaaaaaa', label: 'Apply main.rs', timeMs: 1796900000000 },
]

function bridge() {
  return {
    ...createPreviewBridge(),
    environment: 'native' as const,
    checkpointList: vi.fn().mockResolvedValue(snapshots),
    checkpointRestore: vi.fn().mockResolvedValue(['notes.txt']),
  }
}

describe('checkpoint panel (injected IPC, not native git)', () => {
  it('lists checkpoints newest first and restores one with a single click', async () => {
    const api = bridge()
    const user = userEvent.setup()
    render(<CheckpointPanel bridge={api} project={project} locale="en" active />)
    const items = await screen.findAllByRole('listitem')
    expect(items).toHaveLength(2)
    expect(items[0]).toHaveTextContent('Apply notes.txt')
    expect(items[1]).toHaveTextContent('Apply main.rs')
    await user.click(screen.getAllByRole('button', { name: 'Restore' })[0])
    await waitFor(() => expect(api.checkpointRestore).toHaveBeenCalledWith('demo', 'bbbbbbb'))
    expect(await screen.findByText('Files restored from the checkpoint.')).toBeVisible()
  })

  it('shows the clear git-required message for non-git folders', async () => {
    const api = bridge()
    api.checkpointList.mockRejectedValue({ code: 'git_required' })
    render(<CheckpointPanel bridge={api} project={project} locale="en" active />)
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'This feature needs Git in the project folder.',
    )
  })

  it('loads only when active and falls back to empty state without support', async () => {
    const api = bridge()
    const user = userEvent.setup()
    const view = render(
      <CheckpointPanel bridge={api} project={project} locale="en" active={false} />,
    )
    expect(api.checkpointList).not.toHaveBeenCalled()
    view.rerender(<CheckpointPanel bridge={api} project={project} locale="en" active />)
    await waitFor(() => expect(api.checkpointList).toHaveBeenCalledWith('demo'))
    await user.click(screen.getByRole('button', { name: 'Refresh activity' }))
    await waitFor(() => expect(api.checkpointList).toHaveBeenCalledTimes(2))
    const bare = { ...createPreviewBridge(), environment: 'native' as const }
    render(<CheckpointPanel bridge={bare} project={project} locale="en" active />)
    expect(
      await screen.findByText('No checkpoints yet. Each applied change creates one automatically.'),
    ).toBeVisible()
  })
})
