import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import type { AuditEntry } from '../../lib/contracts'
import { AuditPanel } from './ProjectPanels'

const rows: AuditEntry[] = [
  {
    seq: 2,
    timeMs: 1796900001000,
    actor: 'user',
    action: 'approval',
    target: 'rm -rf build',
    decision: 'allow',
    ruleId: null,
    ok: true,
  },
  {
    seq: 1,
    timeMs: 1796900000000,
    actor: 'user',
    action: 'command',
    target: 'rm -rf build',
    decision: 'ask',
    ruleId: null,
    ok: true,
  },
]

function bridge() {
  return {
    ...createPreviewBridge(),
    environment: 'native' as const,
    auditEntries: vi.fn().mockResolvedValue(rows),
    exportAuditLog: vi.fn().mockResolvedValue('/tmp/trulek-audit.jsonl'),
  }
}

describe('audit panel (injected IPC, not native storage)', () => {
  it('shows recorded actions in backend order and exports the log file', async () => {
    const api = bridge()
    const user = userEvent.setup()
    render(<AuditPanel bridge={api} locale="en" active />)
    const items = await screen.findAllByRole('listitem')
    expect(items).toHaveLength(2)
    expect(items[0]).toHaveTextContent('approval')
    expect(items[1]).toHaveTextContent('command')
    await user.click(screen.getByRole('button', { name: 'Export log' }))
    await waitFor(() => expect(api.exportAuditLog).toHaveBeenCalledTimes(1))
    expect(await screen.findByText(/Log exported to/)).toBeVisible()
  })

  it('loads only when open and treats a cancelled export as no failure', async () => {
    const api = bridge()
    api.exportAuditLog.mockResolvedValue(null)
    const user = userEvent.setup()
    const view = render(<AuditPanel bridge={api} locale="en" active={false} />)
    expect(api.auditEntries).not.toHaveBeenCalled()
    view.rerender(<AuditPanel bridge={api} locale="en" active />)
    await screen.findAllByRole('listitem')
    await user.click(screen.getByRole('button', { name: 'Export log' }))
    expect(await screen.findByText('Export cancelled.')).toBeVisible()
    expect(screen.queryByRole('alert')).toBeNull()
  })
})
