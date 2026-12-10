import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { ShellSettingsPanel } from './ShellSettings'
import { createPreviewBridge } from '../../lib/preview'
import type { ShellSettings } from '../../lib/contracts'
const settings: ShellSettings = {
  preferences: { terminal: { shell: 'auto' }, agent: { shell: 'auto' } },
  options: [
    { shell: 'bash', label: 'Bash', path: '/bin/bash' },
    { shell: 'zsh', label: 'Zsh', path: null },
  ],
  terminal: { path: '/bin/bash', dialect: 'posix' },
  agent: { path: '/bin/bash', dialect: 'posix' },
}
function setup() {
  return {
    ...createPreviewBridge(),
    environment: 'native' as const,
    shellSettings: vi.fn().mockResolvedValue(structuredClone(settings)),
    setShellPreferences: vi
      .fn()
      .mockImplementation(async (preferences) => ({ ...settings, preferences })),
    pickShellExecutable: vi
      .fn<() => Promise<string | null>>()
      .mockResolvedValue('/opt/custom shell'),
  }
}
describe('shell defaults only — never a terminal execution test', () => {
  it('saves separate lanes with manual path and explicit dialect, without auto saving', async () => {
    const bridge = setup(),
      user = userEvent.setup()
    render(<ShellSettingsPanel bridge={bridge} locale="en" active />)
    const terminal = screen.getByRole('group', { name: 'User terminal' })
    await waitFor(() =>
      expect(within(terminal).getByRole('combobox', { name: 'User terminal' })).toBeEnabled(),
    )
    expect(within(terminal).getByRole('option', { name: 'Zsh · Not found' })).toBeDisabled()
    await user.selectOptions(
      within(terminal).getByRole('combobox', { name: 'User terminal' }),
      'custom',
    )
    const save = screen.getByRole('button', { name: 'Save shell settings' })
    expect(save).toBeDisabled()
    await user.type(within(terminal).getByRole('textbox'), '/opt/my shell')
    await user.selectOptions(
      within(terminal).getByRole('combobox', { name: 'Custom shell syntax' }),
      'powershell',
    )
    expect(bridge.setShellPreferences).not.toHaveBeenCalled()
    await user.click(save)
    expect(bridge.setShellPreferences).toHaveBeenCalledExactlyOnceWith({
      terminal: { shell: 'custom', path: '/opt/my shell', dialect: 'powershell' },
      agent: { shell: 'auto' },
    })
    expect(screen.getByRole('status')).toHaveTextContent('No process was started or stopped')
  })
  it('preserves manual edits on rescan and hidden/reopen, and handles picker cancellation/errors safely', async () => {
    const bridge = setup(),
      user = userEvent.setup()
    const view = render(<ShellSettingsPanel bridge={bridge} locale="en" active />)
    const terminal = screen.getByRole('group', { name: 'User terminal' })
    await waitFor(() =>
      expect(within(terminal).getByRole('combobox', { name: 'User terminal' })).toBeEnabled(),
    )
    await user.selectOptions(
      within(terminal).getByRole('combobox', { name: 'User terminal' }),
      'custom',
    )
    await user.click(within(terminal).getByRole('button', { name: 'Choose executable…' }))
    expect(within(terminal).getByRole('textbox')).toHaveValue('/opt/custom shell')
    bridge.pickShellExecutable.mockResolvedValueOnce(null)
    await user.click(within(terminal).getByRole('button', { name: 'Choose executable…' }))
    expect(within(terminal).getByRole('textbox')).toHaveValue('/opt/custom shell')
    await user.click(screen.getByRole('button', { name: 'Rescan shells' }))
    view.rerender(<ShellSettingsPanel bridge={bridge} locale="en" active={false} />)
    view.rerender(<ShellSettingsPanel bridge={bridge} locale="en" active />)
    await waitFor(() => expect(within(terminal).getByRole('textbox')).toBeEnabled())
    expect(within(terminal).getByRole('textbox')).toHaveValue('/opt/custom shell')
    bridge.setShellPreferences.mockRejectedValueOnce({
      code: 'not_found',
      message: 'PRIVATE_PATH_ERROR',
    })
    await user.click(screen.getByRole('button', { name: 'Save shell settings' }))
    expect(screen.getByRole('alert')).not.toHaveTextContent('PRIVATE_PATH_ERROR')
    expect(screen.queryByRole('status')).not.toBeInTheDocument()
  })
  it('does not claim device shell detection or allow saving from the fixture browser', async () => {
    render(<ShellSettingsPanel bridge={createPreviewBridge()} locale="en" active />)
    expect(
      screen.getByText('The web preview does not detect or execute device shells.'),
    ).toBeVisible()
    expect(screen.getByRole('button', { name: 'Save shell settings' })).toBeDisabled()
  })
})
