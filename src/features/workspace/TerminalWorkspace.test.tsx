import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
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
    constructor(options: { disableStdin: boolean }) {
      mock.options.disableStdin = options.disableStdin
    }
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
  vi.useRealTimers()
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
  it('halts queued input on overflow and never resumes uncertain input after tab remount', async () => {
    const { api, rerender } = setup(true)
    api.terminalInput.mockResolvedValue(undefined)
    await userEvent.click(screen.getByRole('button', { name: 'New terminal' }))
    await waitFor(() => expect(mock.data).not.toBeNull())
    await act(async () => {
      mock.data?.('queued')
      mock.data?.('x'.repeat(17000))
      mock.data?.('must-not-send')
    })
    expect(api.terminalInput).not.toHaveBeenCalled()
    expect(mock.options.disableStdin).toBe(true)
    expect(screen.getByText(/some input may already have been received/)).toBeInTheDocument()
    const props = {
      bridge: api as unknown as WorkspaceBridge,
      project: null,
      locale: 'en' as const,
    }
    rerender(<TerminalWorkspace {...props} active={false} />)
    rerender(<TerminalWorkspace {...props} active />)
    await act(async () => {
      mock.data?.('still-must-not-send')
    })
    expect(api.terminalInput).not.toHaveBeenCalled()
  })
  it('recovers a transient poll failure at the last cursor without replaying input', async () => {
    const { api } = setup(true)
    api.terminalPoll
      .mockResolvedValueOnce({
        bytes: [65],
        cursor: 1,
        truncated: false,
        exitCode: null,
        done: false,
      })
      .mockRejectedValueOnce({ code: 'io' })
      .mockResolvedValue({ bytes: [], cursor: 1, truncated: false, exitCode: null, done: false })
    await userEvent.click(screen.getByRole('button', { name: 'New terminal' }))
    await waitFor(() =>
      expect(screen.getByText(/Terminal output disconnected/)).toBeInTheDocument(),
    )
    expect(mock.options.disableStdin).toBe(true)
    await waitFor(() => expect(api.terminalPoll.mock.calls.length).toBeGreaterThanOrEqual(3))
    expect(api.terminalPoll.mock.calls[2]).toEqual(['pty1', 1])
    expect(mock.options.disableStdin).toBe(false)
    expect(api.terminalInput).not.toHaveBeenCalled()
  })
  it('never sends later chunks or replays accepted input when the second chunk fails', async () => {
    const { api } = setup(true)
    api.terminalInput.mockResolvedValueOnce(undefined)
    await userEvent.click(screen.getByRole('button', { name: 'New terminal' }))
    await act(async () => {
      mock.data?.('\x1b[200~' + 'x'.repeat(3000) + '\x1b[201~')
    })
    expect(api.terminalInput).toHaveBeenCalledTimes(2)
    expect(mock.options.disableStdin).toBe(true)
    await act(async () => {
      mock.data?.('not-sent')
    })
    expect(api.terminalInput).toHaveBeenCalledTimes(2)
    expect(screen.getByText(/some input may already have been received/)).toBeInTheDocument()
  })
  it('does not repeatedly poll a missing terminal and disables input', async () => {
    const { api } = setup(true)
    api.terminalPoll.mockRejectedValue({ code: 'not_found' })
    await userEvent.click(screen.getByRole('button', { name: 'New terminal' }))
    await waitFor(() =>
      expect(screen.getByText(/Terminal output disconnected/)).toBeInTheDocument(),
    )
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 350))
    })
    expect(api.terminalPoll).toHaveBeenCalledTimes(1)
    expect(mock.options.disableStdin).toBe(true)
    expect(api.terminalInput).not.toHaveBeenCalled()
  })
  it('blocks a partially queued paste across tab changes, even after a late successful input reply', async () => {
    let complete!: () => void
    const pending = new Promise<void>((resolve) => {
      complete = resolve
    })
    const { api, rerender } = setup(true)
    api.terminalInput.mockReturnValueOnce(pending)
    await userEvent.click(screen.getByRole('button', { name: 'New terminal' }))
    await act(async () => {
      mock.data?.('x'.repeat(3000))
    })
    expect(api.terminalInput).toHaveBeenCalledTimes(1)
    const props = {
      bridge: api as unknown as WorkspaceBridge,
      project: null,
      locale: 'en' as const,
    }
    rerender(<TerminalWorkspace {...props} active={false} />)
    rerender(<TerminalWorkspace {...props} active />)
    await act(async () => {
      complete()
    })
    expect(mock.options.disableStdin).toBe(true)
    expect(screen.getByText(/some input may already have been received/)).toBeInTheDocument()
    await act(async () => {
      mock.data?.('must-not-send')
    })
    expect(api.terminalInput).toHaveBeenCalledTimes(1)
  })
  it('bounds persistent poll errors to three retries', async () => {
    const { api, unmount } = setup(true)
    api.terminalPoll.mockRejectedValue({ code: 'io' })
    vi.useFakeTimers()
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'New terminal' }))
    })
    expect(api.terminalPoll).toHaveBeenCalledTimes(1)
    for (const delay of [250, 500, 1000]) {
      await act(async () => {
        await vi.advanceTimersByTimeAsync(delay)
      })
    }
    expect(api.terminalPoll).toHaveBeenCalledTimes(4)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(10000)
    })
    expect(api.terminalPoll).toHaveBeenCalledTimes(4)
    expect(mock.options.disableStdin).toBe(true)
    unmount()
    expect(vi.getTimerCount()).toBe(0)
  })
  it('does not accept input until the first output poll succeeds', async () => {
    let complete!: (value: {
      bytes: number[]
      cursor: number
      truncated: boolean
      exitCode: null
      done: boolean
    }) => void
    const { api } = setup(true)
    api.terminalPoll.mockReturnValueOnce(
      new Promise((resolve) => {
        complete = resolve
      }),
    )
    api.terminalInput.mockResolvedValue(undefined)
    await userEvent.click(screen.getByRole('button', { name: 'New terminal' }))
    expect(mock.options.disableStdin).toBe(true)
    await act(async () => {
      mock.data?.('not-before-output')
    })
    expect(api.terminalInput).not.toHaveBeenCalled()
    await act(async () => {
      complete({ bytes: [], cursor: 0, truncated: false, exitCode: null, done: false })
    })
    expect(mock.options.disableStdin).toBe(false)
    await act(async () => {
      mock.data?.('after-output')
    })
    expect(api.terminalInput).toHaveBeenCalledExactlyOnceWith('pty1', 'after-output')
  })
  it('cancels an outstanding retry when unmounted without sending input or closing the native shell', async () => {
    const { api, unmount } = setup(true)
    api.terminalPoll.mockRejectedValue({ code: 'io' })
    vi.useFakeTimers()
    await act(async () => {
      fireEvent.click(screen.getByRole('button', { name: 'New terminal' }))
    })
    expect(api.terminalPoll).toHaveBeenCalledTimes(1)
    expect(vi.getTimerCount()).toBeGreaterThan(0)
    unmount()
    expect(vi.getTimerCount()).toBe(0)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(10000)
    })
    expect(api.terminalPoll).toHaveBeenCalledTimes(1)
    expect(api.terminalInput).not.toHaveBeenCalled()
    expect(api.terminalClose).not.toHaveBeenCalled()
  })
})
