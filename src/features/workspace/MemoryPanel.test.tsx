import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import type { MemoryFile, Project } from '../../lib/contracts'
import { MemoryPanel } from './ProjectPanels'

const project: Project = { id: 'demo', name: 'Demo', path: 'demo' }

const memory: MemoryFile = {
  path: 'TRULEK.md',
  content: 'Aturan proyek:\n- jangan ubah berkas X',
}

function bridge() {
  return {
    ...createPreviewBridge(),
    environment: 'native' as const,
    memorySave: vi.fn().mockResolvedValue(undefined),
  }
}

describe('project memory panel (injected IPC, not the agent)', () => {
  it('shows the loaded memory and saves edits to TRULEK.md', async () => {
    const api = bridge()
    const onSaved = vi.fn()
    const user = userEvent.setup()
    render(
      <MemoryPanel
        bridge={api}
        project={project}
        locale="en"
        active
        memory={memory}
        onSaved={onSaved}
      />,
    )
    const editor = screen.getByRole('textbox', { name: 'Project Memory' })
    await waitFor(() => expect(editor).toHaveValue('Aturan proyek:\n- jangan ubah berkas X'))
    await user.clear(editor)
    await user.type(editor, 'new rules')
    await user.click(screen.getByRole('button', { name: 'Save memory' }))
    await waitFor(() => expect(api.memorySave).toHaveBeenCalledWith('demo', 'new rules'))
    expect(onSaved).toHaveBeenCalledWith({ path: 'TRULEK.md', content: 'new rules' })
    expect(await screen.findByText('Memory saved.')).toBeVisible()
  })

  it('surfaces a clear error when saving fails', async () => {
    const api = bridge()
    api.memorySave.mockRejectedValue({ code: 'invalid_request' })
    const user = userEvent.setup()
    render(
      <MemoryPanel
        bridge={api}
        project={project}
        locale="en"
        active
        memory={null}
        onSaved={vi.fn()}
      />,
    )
    await user.click(screen.getByRole('button', { name: 'Save memory' }))
    const alert = await screen.findByRole('alert')
    expect(alert).toHaveTextContent('Invalid request. Check the fields and try again.')
  })
})
