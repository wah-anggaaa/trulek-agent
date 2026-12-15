import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import { PermissionsSection } from './PermissionsSection'

function bridge() {
  return {
    ...createPreviewBridge(),
    environment: 'native' as const,
    commandRules: vi
      .fn()
      .mockImplementation((scope: string | null) =>
        Promise.resolve(
          scope === null
            ? { rules: [{ id: 'r0', action: 'command', pattern: 'rm *', decision: 'deny' }] }
            : { rules: [] },
        ),
      ),
    saveCommandRules: vi.fn().mockResolvedValue(undefined),
  }
}

describe('permissions section (injected IPC, not native rules)', () => {
  it('lists global and project rules for their own scopes', async () => {
    const api = bridge()
    render(<PermissionsSection bridge={api} locale="en" projectId="p1" active />)
    const global = screen.getByRole('region', { name: 'Global rules' })
    await within(global).findByText('rm *')
    expect(within(global).getByText('deny')).toBeVisible()
    await waitFor(() => expect(api.commandRules).toHaveBeenCalledWith(null))
    await waitFor(() => expect(api.commandRules).toHaveBeenCalledWith('p1'))
  })

  it('adds a project rule and saves the full set', async () => {
    const api = bridge()
    const user = userEvent.setup()
    render(<PermissionsSection bridge={api} locale="en" projectId="p1" active />)
    const project = screen.getByRole('region', { name: 'Project rules' })
    await user.type(within(project).getByRole('textbox', { name: 'Pattern' }), 'git push*')
    await user.selectOptions(within(project).getByRole('combobox', { name: 'Decision' }), 'deny')
    await user.click(within(project).getByRole('button', { name: 'Add rule' }))
    await waitFor(() => expect(api.saveCommandRules).toHaveBeenCalledTimes(1))
    const [scope, rules] = api.saveCommandRules.mock.calls[0]
    expect(scope).toBe('p1')
    expect(rules.rules[0]).toMatchObject({
      action: 'command',
      pattern: 'git push*',
      decision: 'deny',
    })
  })

  it('deletes a global rule and saves the remaining set', async () => {
    const api = bridge()
    const user = userEvent.setup()
    render(<PermissionsSection bridge={api} locale="en" projectId="p1" active />)
    const global = screen.getByRole('region', { name: 'Global rules' })
    await within(global).findByText('rm *')
    await user.click(within(global).getByRole('button', { name: 'Delete' }))
    await waitFor(() => expect(api.saveCommandRules).toHaveBeenCalledTimes(1))
    const [scope, rules] = api.saveCommandRules.mock.calls[0]
    expect(scope).toBeNull()
    expect(rules.rules).toEqual([])
  })
})
