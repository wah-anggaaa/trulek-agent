import { act, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { WorkspaceBridge } from '../../lib/contracts'
const mock = vi.hoisted(() => ({
  data: null as null | ((data: string) => void),
  options: { disableStdin: false },
}))
vi.mock('@xterm/xterm', () => ({
  Terminal: class {
    options = mock.options
    cols = 80
    rows = 24
    loadAddon() {}
    open() {}
    focus() {}
    write() {}
    writeln() {}
    dispose() {}
    onData(handler: (data: string) => void) {
      mock.data = handler
      return {
        dispose() {
          mock.data = null
        },
      }
    }
  },
}))
vi.mock('@xterm/addon-fit', () => ({
  FitAddon: class {
    fit() {}
  },
}))
import { TerminalWorkspace } from './TerminalWorkspace'
afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  mock.options.disableStdin = false
})
function setup(confirm: boolean) {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      disconnect() {}
    },
  )
  vi.spyOn(window, 'confirm').mockReturnValue(confirm)
  const info = {
    id: 'pty1',
    projectId: 'p1',
    cwd: '/synthetic/project',
    shell: 'sh',
    exitCode: null,
  }
  const api = {
    environment: 'native',
    terminalStart: vi.fn().mockResolvedValue(info),
    terminalList: vi.fn().mockResolvedValue([]),
    terminalInput: vi.fn().mockRejectedValue({ code: 'io', message: 'RAW_WRITE_MUST_NOT_RENDER' }),
    terminalResize: vi.fn().mockResolvedValue(undefined),
    terminalPoll: vi
      .fn()
      .mockResolvedValue({ bytes: [], cursor: 0, truncated: false, exitCode: null, done: false }),
    terminalClose: vi.fn().mockResolvedValue(undefined),
    shellSettings: vi.fn().mockResolvedValue({
      options: [],
      preferences: { terminal: { shell: 'auto' }, agent: { shell: 'auto' } },
      terminal: { path: '/bin/sh', dialect: 'posix' },
      agent: { path: '/bin/sh', dialect: 'posix' },
    }),
  }
  const view = render(
    <TerminalWorkspace
      bridge={api as unknown as WorkspaceBridge}
      project={{ id: 'p1', name: 'Project', path: '/synthetic/project' }}
      active
      locale="en"
    />,
  )
  return { api, ...view }
}
describe('user-owned terminal renderer (mocked xterm, not native PTY)', () => {
  it('does not spawn on mount or after a declined host-access confirmation', async () => {
    const { api } = setup(false)
    await userEvent.click(screen.getByRole('button', { name: 'New terminal' }))
    expect(api.terminalStart).not.toHaveBeenCalled()
    expect(api.terminalInput).not.toHaveBeenCalled()
  })
  it('stops the remainder of a multi-chunk paste after uncertain input and never retries or closes on unmount', async () => {
    const { api, unmount } = setup(true)
    await userEvent.click(screen.getByRole('button', { name: 'New terminal' }))
    expect(api.terminalStart).toHaveBeenCalledExactlyOnceWith('p1', null, 80, 24, true)
    expect(api.shellSettings).not.toHaveBeenCalled()
    expect(screen.queryByRole('combobox')).not.toBeInTheDocument()
    await waitFor(() => expect(mock.data).not.toBeNull())
    await act(async () => {
      mock.data?.('x'.repeat(3000))
    })
    expect(api.terminalInput).toHaveBeenCalledTimes(1)
    expect(api.terminalInput).toHaveBeenCalledWith('pty1', 'x'.repeat(1000))
    expect(mock.options.disableStdin).toBe(true)
    expect(document.body.textContent).not.toContain('RAW_WRITE_MUST_NOT_RENDER')
    unmount()
    expect(api.terminalClose).not.toHaveBeenCalled()
  })
})
