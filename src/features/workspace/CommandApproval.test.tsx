import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import type { PendingCommand } from '../../lib/contracts'
import { CommandApproval } from './CommandApproval'

const pending: PendingCommand = {
  id: 'cmd-1',
  terminalId: 't1',
  command: 'rm -rf build',
  ruleId: null,
}

function bridge() {
  return {
    ...createPreviewBridge(),
    environment: 'native' as const,
    commandPending: vi.fn().mockResolvedValueOnce([pending]).mockResolvedValue([]),
    commandDecide: vi.fn().mockResolvedValue(undefined),
    commandRules: vi.fn().mockResolvedValue({ rules: [] }),
    saveCommandRules: vi.fn().mockResolvedValue(undefined),
  }
}

describe('command approval dialog (injected IPC, not the native gate)', () => {
  it('shows the risky command and allow forwards the approval', async () => {
    const api = bridge()
    const user = userEvent.setup()
    render(<CommandApproval bridge={api} locale="en" projectId="p1" />)
    expect(await screen.findByText('rm -rf build')).toBeVisible()
    await user.click(screen.getByRole('button', { name: 'Allow' }))
    await waitFor(() => expect(api.commandDecide).toHaveBeenCalledWith('cmd-1', true))
    expect(api.saveCommandRules).not.toHaveBeenCalled()
    await waitFor(() => expect(screen.queryByText('rm -rf build')).toBeNull())
  })

  it('deny rejects the command and remember adds a project rule', async () => {
    const api = bridge()
    const user = userEvent.setup()
    render(<CommandApproval bridge={api} locale="en" projectId="p1" />)
    await screen.findByText('rm -rf build')
    await user.click(screen.getByRole('checkbox', { name: 'Remember for this project' }))
    await user.click(screen.getByRole('button', { name: 'Deny' }))
    await waitFor(() => expect(api.commandDecide).toHaveBeenCalledWith('cmd-1', false))
    await waitFor(() => expect(api.saveCommandRules).toHaveBeenCalledTimes(1))
    const [scope, rules] = api.saveCommandRules.mock.calls[0]
    expect(scope).toBe('p1')
    expect(rules.rules[0]).toMatchObject({
      action: 'command',
      pattern: 'rm -rf build',
      decision: 'deny',
    })
    await waitFor(() => expect(screen.queryByText('rm -rf build')).toBeNull())
  })

  it('hides the remember option without a project', async () => {
    const api = bridge()
    render(<CommandApproval bridge={api} locale="en" projectId={null} />)
    await screen.findByText('rm -rf build')
    expect(screen.getByRole('checkbox', { name: 'Remember for this project' })).toBeDisabled()
  })
})
