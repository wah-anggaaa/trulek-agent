import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest'
import { App } from '../../App'
import { createPreviewBridge } from '../../lib/preview'
import type { WorkspaceBridge, Project, Session, ProviderStatus } from '../../lib/contracts'

const project: Project = { id: 'p1', name: 'loka-site', path: '/sample/loka-site' }
function bridge(): WorkspaceBridge {
  return {
    environment: 'native',
    getActivity: vi.fn().mockResolvedValue([]),
    clearActivity: vi.fn().mockResolvedValue(undefined),
    terminalStart: vi.fn().mockRejectedValue({ code: 'unavailable' }),
    terminalList: vi.fn().mockResolvedValue([]),
    terminalPoll: vi.fn().mockRejectedValue({ code: 'unavailable' }),
    terminalInput: vi.fn().mockRejectedValue({ code: 'unavailable' }),
    terminalResize: vi.fn().mockRejectedValue({ code: 'unavailable' }),
    terminalClose: vi.fn().mockResolvedValue(undefined),
    projectChanges: vi.fn().mockRejectedValue({ code: 'unavailable' }),
    openProjectPreview: vi.fn().mockRejectedValue({ code: 'unavailable' }),
    shellSettings: vi.fn().mockRejectedValue({ code: 'unavailable' }),
    setShellPreferences: vi.fn().mockRejectedValue({ code: 'unavailable' }),
    pickShellExecutable: vi.fn().mockResolvedValue(null),
    fetchModels: vi.fn().mockRejectedValue({ code: 'provider_unavailable' }),
    credentialPolicy: vi
      .fn()
      .mockResolvedValue({ enabled: false, maxBytes: 2560, backend: 'unavailable' }),
    replaceProviderKey: vi.fn().mockRejectedValue({ code: 'credential_unavailable' }),
    deleteProviderKey: vi.fn().mockRejectedValue({ code: 'credential_unavailable' }),
    startTurn: vi.fn().mockRejectedValue({ code: 'provider_unavailable' }),
    pollTurn: vi.fn(),
    stopTurn: vi.fn().mockResolvedValue(false),
    acknowledgeTurn: vi.fn().mockResolvedValue(undefined),
    pendingTurns: vi.fn().mockResolvedValue([]),
    snapshot: vi.fn().mockResolvedValue({ locale: 'id', projects: [], lastProjectId: null }),
    pickWorkspace: vi.fn().mockResolvedValue(project),
    activateRecent: vi.fn().mockResolvedValue(project),
    listDirectory: vi.fn().mockResolvedValue({
      entries: [{ name: 'README.md', path: 'README.md', kind: 'file' }],
      truncated: false,
      skippedEntries: 0,
    }),
    readText: vi.fn().mockResolvedValue({
      path: 'README.md',
      content: '<script>alert("not html")</script>',
      bytes: 40,
    }),
    setLocale: vi.fn().mockResolvedValue(undefined),
    providerStatus: vi.fn().mockResolvedValue({
      config: null,
      liveEnabled: false,
      blocked: false,
      closed: false,
      recoveredTurns: 0,
      pendingTickets: 0,
    }),
    setProviderConfig: vi.fn().mockResolvedValue(undefined),
    clearProviderConfig: vi.fn().mockResolvedValue(undefined),
    createSession: vi.fn(),
    listSessions: vi.fn().mockResolvedValue([]),
    listTurns: vi.fn().mockResolvedValue([]),
  }
}

describe('workspace flow', () => {
  beforeAll(() => {
    // jsdom lacks native dialog methods; modal focus/inert behavior is tested in Chromium.
    Object.defineProperty(HTMLDialogElement.prototype, 'showModal', {
      configurable: true,
      value() {
        this.setAttribute('open', '')
      },
    })
    Object.defineProperty(HTMLDialogElement.prototype, 'close', {
      configurable: true,
      value() {
        this.removeAttribute('open')
      },
    })
  })
  afterAll(() => {
    Reflect.deleteProperty(HTMLDialogElement.prototype, 'showModal')
    Reflect.deleteProperty(HTMLDialogElement.prototype, 'close')
  })

  it('shows a scroll-to-bottom control only while the transcript is scrolled away', async () => {
    const api = bridge()
    render(<App bridge={api} />)
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Buka folder proyek' })).toBeEnabled(),
    )
    expect(screen.queryByRole('button', { name: 'Gulir ke bawah' })).not.toBeInTheDocument()
    const scroll = document.querySelector('.main-scroll') as HTMLElement
    Object.defineProperty(scroll, 'scrollHeight', { value: 800, configurable: true })
    Object.defineProperty(scroll, 'clientHeight', { value: 300, configurable: true })
    Object.defineProperty(scroll, 'scrollTop', { value: 0, writable: true, configurable: true })
    fireEvent.scroll(scroll)
    expect(await screen.findByRole('button', { name: 'Gulir ke bawah' })).toBeInTheDocument()
    act(() => {
      scroll.scrollTop = 500
    })
    fireEvent.scroll(scroll)
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: 'Gulir ke bawah' })).not.toBeInTheDocument(),
    )
  })
  it('keeps the initial center empty with folder access in the composer and panels folded', async () => {
    const api = bridge()
    const { container } = render(<App bridge={api} />)
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Buka folder proyek' })).toBeEnabled(),
    )
    expect(container.querySelector('.main-scroll .session-history')).not.toBeInTheDocument()
    expect(
      screen.getByRole('button', { name: 'Buka folder proyek' }).closest('.composer-box'),
    ).not.toBeNull()
    expect(screen.queryByRole('complementary')).not.toBeInTheDocument()
    expect(container.querySelector('header')).toBeNull()
    expect(screen.getByRole('navigation').closest('main')).not.toBeNull()
    expect(container.querySelector('.brand')?.closest('.sidebar')).not.toBeNull()
  })
  it('accepts a local draft without sending or inventing an agent response', async () => {
    const api = bridge()
    const user = userEvent.setup()
    const { container } = render(<App bridge={api} />)
    const input = screen.getByRole('textbox', { name: 'Draf pesan' })
    await user.type(input, 'Tinjau kode ini{Enter}tanpa mengubahnya')
    expect(input).toHaveValue('Tinjau kode ini\ntanpa mengubahnya')
    expect(screen.getByRole('button', { name: 'Kirim pesan' })).toBeDisabled()
    expect(container.querySelector('#chat-availability')).toHaveTextContent('Agent belum terhubung')
    expect(api.readText).not.toHaveBeenCalled()
    expect(container.querySelector('.main-scroll .session-history')).not.toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Buka navigasi' }))
    await user.click(
      within(screen.getByRole('navigation')).getByRole('button', { name: 'Pengaturan' }),
    )
    await user.selectOptions(
      within(screen.getByRole('dialog')).getByRole('combobox', { name: 'Bahasa antarmuka' }),
      'en',
    )
    await user.click(screen.getByRole('button', { name: 'Close settings' }))
    expect(screen.getByRole('textbox', { name: 'Message draft' })).toHaveValue(
      'Tinjau kode ini\ntanpa mengubahnya',
    )
    expect(screen.getByRole('button', { name: 'Send message' })).toBeDisabled()
  })
  it('opens a workspace and renders file contents as text, never HTML', async () => {
    const api = bridge()
    const user = userEvent.setup()
    render(<App bridge={api} />)
    await user.click(await screen.findByRole('button', { name: 'Buka folder proyek' }))
    await user.click(await screen.findByRole('button', { name: 'README.md' }))
    expect(await screen.findByText('<script>alert("not html")</script>')).toBeVisible()
    expect(document.querySelector('pre script')).toBeNull()
    expect(api.readText).toHaveBeenCalledWith('p1', 'README.md')
  })
  it('keeps a restored project usable when the initial directory listing fails', async () => {
    const api = bridge()
    vi.mocked(api.snapshot).mockResolvedValue({
      locale: 'id',
      projects: [project],
      lastProjectId: project.id,
    })
    vi.mocked(api.listDirectory).mockRejectedValueOnce({ code: 'io' })
    const user = userEvent.setup()
    render(<App bridge={api} />)
    expect(await screen.findByRole('alert')).toHaveTextContent('Operasi tidak dapat diselesaikan')
    // Native activation already succeeded; retry must use that capability,
    // without making the user pick/activate the folder again.
    await user.click(screen.getByRole('button', { name: 'Buka panel berkas' }))
    const refresh = screen.getByRole('button', { name: 'Muat ulang direktori' })
    expect(refresh).toBeEnabled()
    await user.click(refresh)
    await user.click(await screen.findByRole('button', { name: 'README.md' }))
    expect(api.readText).toHaveBeenCalledWith('p1', 'README.md')
    expect(api.listSessions).toHaveBeenCalledWith('p1', 0)
    expect(api.activateRecent).toHaveBeenCalledExactlyOnceWith('p1')
    expect(api.pickWorkspace).not.toHaveBeenCalled()
  })
  it('does not select a recent project when native activation itself fails', async () => {
    const api = bridge()
    vi.mocked(api.snapshot).mockResolvedValue({
      locale: 'id',
      projects: [project],
      lastProjectId: project.id,
    })
    vi.mocked(api.activateRecent).mockRejectedValue({ code: 'outside_workspace' })
    render(<App bridge={api} />)
    await screen.findByRole('alert')
    expect(api.listDirectory).not.toHaveBeenCalled()
    expect(api.listSessions).not.toHaveBeenCalledWith('p1', 0)
    expect(screen.getByRole('button', { name: 'Buka folder proyek' })).toBeEnabled()
  })
  it('does not issue a directory read after unmount during recent-project activation', async () => {
    const api = bridge()
    let resolve!: (value: Project) => void
    vi.mocked(api.snapshot).mockResolvedValue({
      locale: 'id',
      projects: [project],
      lastProjectId: project.id,
    })
    vi.mocked(api.activateRecent).mockReturnValue(
      new Promise((done) => {
        resolve = done
      }),
    )
    const view = render(<App bridge={api} />)
    await waitFor(() => expect(api.activateRecent).toHaveBeenCalledWith('p1'))
    view.unmount()
    await act(async () => resolve(project))
    expect(api.listDirectory).not.toHaveBeenCalled()
  })
  it('shows bounded-listing warnings without hiding readable siblings and clears them on refresh', async () => {
    const api = bridge()
    vi.mocked(api.listDirectory).mockResolvedValueOnce({
      entries: [{ name: 'README.md', path: 'README.md', kind: 'file' }],
      truncated: true,
      skippedEntries: 2,
    })
    const user = userEvent.setup()
    render(<App bridge={api} />)
    await user.click(await screen.findByRole('button', { name: 'Buka folder proyek' }))
    expect(await screen.findByText(/maksimal 2.000 entri dipindai/)).toBeVisible()
    expect(screen.getByText(/nama yang tidak didukung.*\(2\)/)).toBeVisible()
    await user.click(screen.getByRole('button', { name: 'README.md' }))
    expect(api.readText).toHaveBeenCalledWith('p1', 'README.md')
    await user.click(screen.getByRole('button', { name: 'Muat ulang direktori' }))
    await waitFor(() =>
      expect(screen.queryByText(/maksimal 2.000 entri dipindai/)).not.toBeInTheDocument(),
    )
    expect(screen.queryByText(/nama yang tidak didukung.*\(2\)/)).not.toBeInTheDocument()
  })
  it('stages an explicitly opened project file and only sends it with a project session', async () => {
    const api = bridge()
    vi.mocked(api.providerStatus).mockResolvedValue({
      config: { preset: 'open_ai', model: 'test-model' },
      liveEnabled: true,
      blocked: false,
      closed: false,
      pendingTickets: 0,
      recoveredTurns: 0,
    })
    vi.mocked(api.listSessions).mockImplementation(async (projectId) =>
      projectId === 'p1'
        ? [
            {
              id: 'project-session',
              title: 'Chat proyek',
              projectId,
              locale: 'id',
              backend: 'text',
              accessMode: 'read_only',
            },
          ]
        : [],
    )
    vi.mocked(api.startTurn).mockRejectedValue({ code: 'file_changed' })
    const user = userEvent.setup()
    render(<App bridge={api} />)
    await user.click(await screen.findByRole('button', { name: 'Buka folder proyek' }))
    await user.click(await screen.findByRole('button', { name: 'README.md' }))
    await user.click(screen.getByRole('button', { name: 'Tanya tentang file ini' }))
    expect(api.startTurn).not.toHaveBeenCalled()
    expect(screen.getByRole('button', { name: 'Kirim pesan' })).toBeDisabled()
    expect(screen.getByRole('button', { name: 'Hapus lampiran README.md' })).toBeVisible()
    await user.click(screen.getByRole('button', { name: 'Buka navigasi' }))
    await user.click(await screen.findByRole('button', { name: 'Chat proyek' }))
    await user.click(screen.getByRole('button', { name: 'Kirim pesan' }))
    await waitFor(() => expect(api.startTurn).toHaveBeenCalledTimes(2))
    expect(api.startTurn).toHaveBeenNthCalledWith(
      1,
      'project-session',
      expect.stringContaining('Jelaskan tujuan'),
      { projectId: 'p1', path: 'README.md', content: '<script>alert("not html")</script>' },
      undefined,
      undefined,
      undefined,
      undefined,
    )
    // A persistent stale-file rejection stays silent: no stale-file warning.
    expect(screen.queryByText(/Isi file sudah berubah/)).not.toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Hapus lampiran README.md' })).toBeVisible()
    expect(api.readText).toHaveBeenCalledTimes(2) // open + one silent refresh retry
    expect(screen.getByRole('button', { name: 'Kirim pesan' })).toBeEnabled()
    // No turn ever started, so the composer progress line stays hidden.
    await waitFor(() =>
      expect(document.querySelector('.composer-progress')?.hasAttribute('data-on')).toBe(false),
    )
  })
  it('sends the refreshed file silently when the staged copy is reported stale', async () => {
    const api = bridge()
    vi.mocked(api.providerStatus).mockResolvedValue({
      config: { preset: 'open_ai', model: 'test-model' },
      liveEnabled: true,
      blocked: false,
      closed: false,
      pendingTickets: 0,
      recoveredTurns: 0,
    })
    vi.mocked(api.listSessions).mockImplementation(async (projectId) =>
      projectId === 'p1'
        ? [
            {
              id: 'project-session',
              title: 'Chat proyek',
              projectId,
              locale: 'id',
              backend: 'text',
              accessMode: 'read_only',
            },
          ]
        : [],
    )
    vi.mocked(api.readText)
      .mockResolvedValueOnce({ path: 'README.md', content: 'stale copy', bytes: 10 })
      .mockResolvedValueOnce({ path: 'README.md', content: 'fresh copy', bytes: 10 })
    vi.mocked(api.startTurn)
      .mockRejectedValueOnce({ code: 'file_changed' })
      .mockResolvedValueOnce({ sessionId: 'project-session', turnId: 't1' })
    vi.mocked(api.pollTurn).mockReturnValue(new Promise<never>(() => {}))
    const user = userEvent.setup()
    render(<App bridge={api} />)
    await user.click(await screen.findByRole('button', { name: 'Buka folder proyek' }))
    await user.click(await screen.findByRole('button', { name: 'README.md' }))
    await user.click(screen.getByRole('button', { name: 'Tanya tentang file ini' }))
    await user.click(screen.getByRole('button', { name: 'Buka navigasi' }))
    await user.click(await screen.findByRole('button', { name: 'Chat proyek' }))
    await user.click(screen.getByRole('button', { name: 'Kirim pesan' }))
    await waitFor(() => expect(api.startTurn).toHaveBeenCalledTimes(2))
    expect(api.startTurn).toHaveBeenNthCalledWith(
      2,
      'project-session',
      expect.stringContaining('Jelaskan tujuan'),
      { projectId: 'p1', path: 'README.md', content: 'fresh copy' },
      undefined,
      undefined,
      undefined,
      undefined,
    )
    expect(screen.queryByText(/Isi file sudah berubah/)).not.toBeInTheDocument()
    // The send went through with the refreshed copy, so the staged file is consumed.
    await waitFor(() =>
      expect(
        screen.queryByRole('button', { name: 'Hapus lampiran README.md' }),
      ).not.toBeInTheDocument(),
    )
    // The composer progress line rides along while the turn is active.
    expect(document.querySelector('.composer-progress')?.hasAttribute('data-on')).toBe(true)
  })
  it.each([
    [true, false],
    [false, false],
    [true, true],
  ])(
    'routes production consent without reading in the renderer (approve=%s, review=%s)',
    async (approve, review) => {
      const api = bridge()
      let decision: boolean | undefined
      api.decideProjectRead = vi
        .fn()
        .mockImplementation(async (_ticket, _requestId, allowed: boolean) => {
          decision = allowed
        })
      vi.mocked(api.providerStatus).mockResolvedValue({
        config: { preset: 'open_ai', model: 'test-model' },
        liveEnabled: true,
        blocked: false,
        closed: false,
        pendingTickets: 0,
        recoveredTurns: 0,
      })
      vi.mocked(api.listSessions).mockImplementation(async (projectId) =>
        projectId === 'p1'
          ? [
              {
                id: 'project-session',
                title: 'Chat proyek',
                projectId,
                locale: 'id',
                backend: 'text',
                accessMode: 'read_only',
              },
            ]
          : [],
      )
      const ticket = { sessionId: 'project-session', turnId: 'read-turn' }
      vi.mocked(api.startTurn).mockResolvedValue(ticket)
      vi.mocked(api.pollTurn).mockImplementation(async () =>
        decision === undefined
          ? {
              events: [],
              outcome: null,
              readApproval: {
                requestId: 'read-request',
                projectId: 'p1',
                paths: review ? ['src/halo.txt'] : ['src/halo.txt', 'src/helper.ts'],
                reviewOnly: review,
              },
            }
          : {
              events: [],
              outcome: {
                status: 'finished',
                turn: {
                  id: ticket.turnId,
                  sessionId: ticket.sessionId,
                  ordinal: 1,
                  userText: 'Jelaskan proyek',
                  assistantText: decision ? 'Jawaban setelah persetujuan' : '',
                  state: decision ? 'completed' : 'cancelled',
                  errorCode: decision ? null : 'cancelled',
                },
              },
            },
      )
      const user = userEvent.setup()
      render(<App bridge={api} />)
      await user.click(await screen.findByRole('button', { name: 'Buka folder proyek' }))
      await user.click(screen.getByRole('button', { name: 'Buka navigasi' }))
      await user.click(await screen.findByRole('button', { name: 'Chat proyek' }))
      const optIn = screen.getByRole('checkbox', {
        name: 'Izinkan AI meminta baca hingga empat file proyek untuk tugas ini',
      })
      expect(optIn).not.toBeChecked()
      await user.click(optIn)
      const reviewOption = screen.getByRole('checkbox', {
        name: 'Minta usulan perubahan untuk review saja — tidak menulis file',
      })
      expect(reviewOption).not.toBeChecked()
      if (review) await user.click(reviewOption)
      await user.type(screen.getByRole('textbox', { name: 'Draf pesan' }), 'Jelaskan proyek')
      await user.click(screen.getByRole('button', { name: 'Kirim pesan' }))
      const approval = await screen.findByRole('group', { name: 'Persetujuan baca file proyek' })
      expect(approval).toHaveTextContent('src/halo.txt')
      if (!review) expect(approval).toHaveTextContent('src/helper.ts')
      expect(approval).toHaveTextContent('provider')
      expect(api.decideProjectRead).not.toHaveBeenCalled()
      expect(api.readText).not.toHaveBeenCalled()
      expect(api.startTurn).toHaveBeenCalledExactlyOnceWith(
        'project-session',
        'Jelaskan proyek',
        undefined,
        true,
        ...(review ? [true] : [undefined]),
        undefined,
        undefined,
      )
      await user.click(
        within(approval).getByRole('button', {
          name: approve ? 'Baca daftar file dan kirim ke provider' : 'Tolak baca',
        }),
      )
      expect(api.decideProjectRead).toHaveBeenCalledExactlyOnceWith(ticket, 'read-request', approve)
      await waitFor(() => expect(api.acknowledgeTurn).toHaveBeenCalledWith(ticket))
      expect(
        screen.queryByRole('group', { name: 'Persetujuan baca file proyek' }),
      ).not.toBeInTheDocument()
      expect(optIn).not.toBeChecked()
      expect(api.readText).not.toHaveBeenCalled()
    },
  )
  it('runs the opt-in mock from the sample folder to an explicitly simulated reply', async () => {
    const user = userEvent.setup()
    render(<App bridge={createPreviewBridge(true)} />)
    expect(screen.getByText(/SIMULASI/)).toBeVisible()
    await user.click(screen.getByRole('button', { name: 'Buka folder proyek' }))
    await user.click(screen.getByRole('button', { name: 'Buka loka-site (contoh)' }))
    await user.click(await screen.findByRole('button', { name: 'README.md' }))
    await user.click(screen.getByRole('button', { name: 'Tanya tentang file ini' }))
    await user.click(screen.getByRole('button', { name: 'Buka navigasi' }))
    await user.click(await screen.findByRole('button', { name: 'Demo README' }))
    await user.click(screen.getByRole('button', { name: 'Kirim pesan' }))
    expect(await screen.findByText(/Simulasi \(bukan jawaban AI\): README.md/)).toBeVisible()
  })
  it('keeps the active workspace when folder selection is cancelled', async () => {
    const api = bridge()
    const user = userEvent.setup()
    render(<App bridge={api} />)
    await user.click(await screen.findByRole('button', { name: 'Buka folder proyek' }))
    await screen.findByRole('button', { name: 'README.md' })
    vi.mocked(api.pickWorkspace).mockResolvedValue(null)
    await user.click(screen.getByRole('button', { name: 'Pilih proyek' }))
    expect(document.querySelector('.context-eyebrow')).toHaveTextContent('loka-site')
  })
  it('maps safe error codes, never prints raw native errors or secrets', async () => {
    const api = bridge()
    const user = userEvent.setup()
    vi.mocked(api.pickWorkspace).mockRejectedValue({
      code: 'permission_denied',
      message: 'secret-token',
    })
    render(<App bridge={api} />)
    await user.click(await screen.findByRole('button', { name: 'Buka folder proyek' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('Izin akses ditolak')
    expect(screen.queryByText(/secret-token/)).not.toBeInTheDocument()
  })
  it('restores the last project through the native bridge', async () => {
    const api = bridge()
    vi.mocked(api.snapshot).mockResolvedValue({
      locale: 'en',
      projects: [project],
      lastProjectId: project.id,
    })
    render(<App bridge={api} />)
    await userEvent.click(await screen.findByRole('button', { name: 'Open files panel' }))
    expect(await screen.findByRole('button', { name: 'README.md' })).toBeVisible()
    expect(api.activateRecent).toHaveBeenCalledWith(project.id)
    expect(document.documentElement.lang).toBe('en')
  })
  it('persists language before changing UI and surfaces persistence failure', async () => {
    const api = bridge()
    const user = userEvent.setup()
    render(<App bridge={api} />)
    await user.click(await screen.findByRole('button', { name: 'Buka navigasi' }))
    await user.click(
      within(screen.getByRole('navigation')).getByRole('button', { name: 'Pengaturan' }),
    )
    const modal = screen.getByRole('dialog')
    const picker = within(modal).getByRole('combobox', { name: 'Bahasa antarmuka' })
    await user.selectOptions(picker, 'en')
    await waitFor(() => expect(api.setLocale).toHaveBeenCalledWith('en'))
    expect(await screen.findByRole('button', { name: 'Open project folder' })).toBeVisible()
    vi.mocked(api.setLocale).mockRejectedValue({ code: 'storage' })
    await user.selectOptions(screen.getByRole('combobox', { name: 'Interface language' }), 'id')
    expect(await within(modal).findByRole('alert')).toHaveTextContent(
      'Local preferences could not be saved',
    )
    expect(screen.getByRole('button', { name: 'Open project folder' })).toBeVisible()
  })
  it('does not auto-activate fixture data or pretend to offer native folder access on the web', async () => {
    const api = bridge()
    Object.defineProperty(api, 'environment', { value: 'unavailable' })
    render(<App bridge={api} />)
    expect(await screen.findByRole('button', { name: 'Buka folder proyek' })).toBeDisabled()
    expect(api.pickWorkspace).not.toHaveBeenCalled()
  })
  it('opens independent panels, resizes with keyboard, and restores focus on Escape without losing a draft', async () => {
    const user = userEvent.setup()
    render(<App bridge={bridge()} />)
    await user.type(screen.getByRole('textbox', { name: 'Draf pesan' }), 'Draf tetap ada')
    const left = screen.getByRole('button', { name: 'Buka navigasi' })
    const right = screen.getByRole('button', { name: 'Buka panel berkas' })
    expect(left).toHaveAttribute('aria-expanded', 'false')
    await user.click(left)
    await user.click(right)
    const resize = screen.getByRole('separator', { name: 'Ukuran panel navigasi' })
    const width = Number(resize.getAttribute('aria-valuenow'))
    resize.focus()
    await user.keyboard('{ArrowRight}')
    expect(Number(resize.getAttribute('aria-valuenow'))).toBe(width + 10)
    await user.keyboard('{Home}')
    expect(resize).toHaveAttribute('aria-valuenow', '180')
    await user.keyboard('{Escape}')
    expect(left).toHaveFocus()
    expect(left).toHaveAttribute('aria-expanded', 'false')
    expect(right).toHaveAttribute('aria-expanded', 'true')
    expect(screen.getByRole('textbox', { name: 'Draf pesan' })).toHaveValue('Draf tetap ada')
    expect(screen.getByRole('tab', { name: /^Perubahan$/ })).toBeEnabled()
    expect(screen.getByRole('tab', { name: /Preview/ })).toBeEnabled()
    expect(screen.getByRole('tab', { name: /Aktivitas/ })).toBeEnabled()
  })
  it('opens settings and saves locale only after success, with safe in-dialog failure feedback', async () => {
    const api = bridge()
    const user = userEvent.setup()
    render(<App bridge={api} />)
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Buka folder proyek' })).toBeEnabled(),
    )
    const trigger = screen.getByRole('button', { name: 'Pengaturan' })
    await user.click(trigger)
    const modal = screen.getByRole('dialog', { name: 'Pengaturan' })
    await user.selectOptions(
      within(modal).getByRole('combobox', { name: 'Bahasa antarmuka' }),
      'en',
    )
    await waitFor(() => expect(api.setLocale).toHaveBeenCalledWith('en'))
    await waitFor(() => expect(document.documentElement.lang).toBe('en'))
    vi.mocked(api.setLocale).mockRejectedValue({
      code: 'storage',
      message: 'never-show-this-secret',
    })
    await user.selectOptions(
      within(modal).getByRole('combobox', { name: 'Interface language' }),
      'id',
    )
    expect(await within(modal).findByRole('alert')).toHaveTextContent(
      'Local preferences could not be saved',
    )
    expect(document.documentElement.lang).toBe('en')
    expect(screen.queryByText(/never-show-this-secret/)).not.toBeInTheDocument()
    await user.click(within(modal).getByRole('button', { name: 'Close settings' }))
    expect(trigger).toHaveFocus()
    expect(modal).not.toHaveAttribute('open')
  })
  it('offers popular providers and validates custom URL before saving or fetching', async () => {
    const api = bridge(),
      user = userEvent.setup()
    vi.mocked(api.credentialPolicy).mockResolvedValue({
      enabled: true,
      maxBytes: 2560,
      backend: 'windows_credential_manager',
    })
    render(<App bridge={api} />)
    await user.click(screen.getByRole('button', { name: 'Provider & Model' }))
    const modal = screen.getByRole('dialog'),
      provider = within(modal).getByRole('combobox', { name: 'Provider' })
    await waitFor(() => expect(provider).toBeEnabled())
    expect(within(provider).getAllByRole('option')).toHaveLength(9)
    for (const id of ['anthropic', 'gemini', 'open_router', 'x_ai', 'groq', 'mistral']) {
      await user.selectOptions(provider, id)
      expect(api.fetchModels).not.toHaveBeenCalled()
    }
    await user.selectOptions(provider, 'custom')
    const name = within(modal).getByRole('textbox', { name: 'Nama provider' }),
      url = within(modal).getByRole('textbox', { name: 'Base URL' })
    await user.type(name, 'Gateway')
    await user.type(url, 'http://127.0.0.1/v1')
    const model = within(modal).getByRole('textbox', { name: 'ID model' }),
      save = within(modal).getByRole('button', { name: 'Simpan konfigurasi' })
    await user.type(model, 'gateway-model')
    expect(save).toBeDisabled()
    expect(within(modal).getByRole('button', { name: 'Ambil daftar model' })).toBeDisabled()
    await user.clear(url)
    await user.type(url, 'https://api.example.com/v1')
    await waitFor(() => expect(save).toBeEnabled())
    await user.click(save)
    expect(api.setProviderConfig).toHaveBeenCalledExactlyOnceWith({
      preset: 'custom',
      model: 'gateway-model',
      custom: { name: 'Gateway', baseUrl: 'https://api.example.com/v1' },
    })
    expect(api.startTurn).not.toHaveBeenCalled()
  })
  it('loads and saves non-secret provider metadata, retaining unsaved edits across close and sections', async () => {
    const api = bridge()
    const status: ProviderStatus = {
      config: { preset: 'open_ai' as const, model: 'stored-model' },
      liveEnabled: false,
      blocked: false,
      closed: false,
      recoveredTurns: 2,
      pendingTickets: 0,
    }
    vi.mocked(api.providerStatus).mockResolvedValue(status)
    vi.mocked(api.setProviderConfig).mockImplementation(async (config) => {
      status.config = config
    })
    const user = userEvent.setup()
    render(<App bridge={api} />)
    await user.click(screen.getByRole('button', { name: 'Provider & Model' }))
    const modal = screen.getByRole('dialog')
    const model = await within(modal).findByRole('textbox', { name: 'ID model' })
    await waitFor(() => expect(model).toHaveValue('stored-model'))
    await user.clear(model)
    await user.type(model, 'https://bad.example')
    expect(within(modal).getByRole('button', { name: 'Simpan konfigurasi' })).toBeDisabled()
    await user.clear(model)
    await user.type(model, 'next-model')
    await user.click(within(modal).getByRole('button', { name: 'Tutup pengaturan' }))
    await user.click(screen.getByRole('button', { name: 'Pengaturan' }))
    await waitFor(() => expect(model).toBeEnabled())
    expect(model).toHaveValue('next-model')
    await user.click(within(modal).getByRole('button', { name: 'Koneksi & Keamanan' }))
    expect(within(modal).getByText('Transport produksi nonaktif')).toBeVisible()
    expect(modal.querySelector('input[type=password]')).toBeNull()
    await user.click(within(modal).getByRole('button', { name: 'Provider & Model' }))
    await user.click(within(modal).getByRole('button', { name: 'Simpan konfigurasi' }))
    expect(await within(modal).findByRole('status')).toHaveTextContent(
      'Konfigurasi tersimpan. Koneksi belum diuji.',
    )
    expect(api.setProviderConfig).toHaveBeenCalledWith({ preset: 'open_ai', model: 'next-model' })
    expect(api.setProviderConfig).toHaveBeenCalledTimes(1)
    await user.click(within(modal).getByRole('button', { name: 'Tutup pengaturan' }))
    expect(screen.getByRole('button', { name: 'Kirim pesan' })).toBeDisabled()
  })
  it('never treats uncertain metadata writes or raw native errors as success or readiness', async () => {
    const api = bridge()
    vi.mocked(api.setProviderConfig).mockRejectedValue({
      code: 'storage',
      message: 'RAW_SECRET_AND_URL',
    })
    const user = userEvent.setup()
    render(<App bridge={api} />)
    await user.click(screen.getByRole('button', { name: 'Provider & Model' }))
    const modal = screen.getByRole('dialog')
    const model = within(modal).getByRole('textbox', { name: 'ID model' })
    await waitFor(() => expect(model).toBeEnabled())
    await user.type(model, 'model-id')
    await user.click(within(modal).getByRole('button', { name: 'Simpan konfigurasi' }))
    expect(await within(modal).findByRole('alert')).toHaveTextContent('Preferensi lokal')
    expect(within(modal).queryByRole('status')).not.toBeInTheDocument()
    await user.click(within(modal).getByRole('button', { name: 'Koneksi & Keamanan' }))
    expect(within(modal).getByText('Status belum diketahui')).toBeVisible()
    await user.click(within(modal).getByRole('button', { name: 'Provider & Model' }))
    expect(screen.queryByText(/RAW_SECRET_AND_URL/)).not.toBeInTheDocument()
    expect(model).toHaveValue('model-id')
    await user.click(within(modal).getByRole('button', { name: 'Muat ulang status lokal' }))
    await waitFor(() => expect(within(modal).queryByRole('alert')).not.toBeInTheDocument())
    expect(model).toHaveValue('model-id')
  })
  it('fetches models for the selected provider and saves only after explicit selection/submit', async () => {
    const api = bridge(),
      user = userEvent.setup()
    vi.mocked(api.credentialPolicy).mockResolvedValue({
      enabled: true,
      maxBytes: 2560,
      backend: 'windows_credential_manager',
    })
    vi.mocked(api.fetchModels).mockResolvedValue(['deepseek-chat', 'deepseek-reasoner'])
    render(<App bridge={api} />)
    await screen.findByRole('button', { name: 'Pengaturan' })
    await user.click(screen.getByRole('button', { name: 'Pengaturan' }))
    const modal = screen.getByRole('dialog')
    await user.click(within(modal).getByRole('button', { name: 'Provider & Model' }))
    await waitFor(() =>
      expect(within(modal).getByRole('combobox', { name: 'Provider' })).toBeEnabled(),
    )
    await user.selectOptions(within(modal).getByRole('combobox', { name: 'Provider' }), 'deep_seek')
    const fetch = within(modal).getByRole('button', { name: 'Ambil daftar model' })
    await waitFor(() => expect(fetch).toBeEnabled())
    await user.click(fetch)
    expect(api.fetchModels).toHaveBeenCalledWith('deep_seek')
    expect(api.setProviderConfig).not.toHaveBeenCalled()
    await user.selectOptions(
      within(modal).getByRole('combobox', { name: 'Model tersedia' }),
      'deepseek-chat',
    )
    expect(within(modal).getByRole('textbox', { name: 'ID model' })).toHaveValue('deepseek-chat')
    await user.click(within(modal).getByRole('button', { name: 'Simpan konfigurasi' }))
    expect(api.setProviderConfig).toHaveBeenCalledWith({
      preset: 'deep_seek',
      model: 'deepseek-chat',
    })
    expect(api.startTurn).not.toHaveBeenCalled()
  })
  it('clears provider metadata only after readback and does not claim to delete credentials', async () => {
    const api = bridge()
    const base = {
      liveEnabled: false,
      blocked: false,
      closed: false,
      recoveredTurns: 0,
      pendingTickets: 0,
    }
    vi.mocked(api.providerStatus).mockImplementation(async () => ({
      ...base,
      config: vi.mocked(api.clearProviderConfig).mock.calls.length
        ? null
        : { preset: 'deep_seek' as const, model: 'model-old' },
    }))
    const user = userEvent.setup()
    render(<App bridge={api} />)
    await user.click(screen.getByRole('button', { name: 'Provider & Model' }))
    const modal = screen.getByRole('dialog')
    const clear = within(modal).getByRole('button', { name: 'Hapus konfigurasi' })
    await waitFor(() => expect(clear).toBeEnabled())
    await user.click(clear)
    expect(api.clearProviderConfig).toHaveBeenCalledTimes(1)
    expect(await within(modal).findByRole('status')).toHaveTextContent(
      'API key tersimpan tidak dihapus',
    )
    expect(within(modal).getByRole('textbox', { name: 'ID model' })).toHaveValue('')
  })
  it('renders native session history as plain text and uses a continuation ordinal, never resending', async () => {
    const api = bridge()
    const session: Session = {
      id: 's1',
      projectId: null,
      title: 'Tinjau proyek',
      locale: 'id',
      backend: 'text',
      accessMode: 'read_only',
    }
    vi.mocked(api.listSessions).mockResolvedValue([session])
    vi.mocked(api.listTurns)
      .mockResolvedValueOnce([
        {
          id: 't1',
          sessionId: 's1',
          ordinal: 7,
          state: 'failed',
          userText: '<script>alert(1)</script>',
          assistantText: '<img src=x onerror=alert(1)>',
          errorCode: 'DO_NOT_SHOW_RAW_ERROR',
        },
      ])
      .mockResolvedValue([])
    const user = userEvent.setup()
    const { container } = render(<App bridge={api} />)
    await user.click(screen.getByRole('button', { name: 'Buka navigasi' }))
    await user.click(await screen.findByRole('button', { name: 'Tinjau proyek' }))
    expect(await screen.findByText('<script>alert(1)</script>')).toBeVisible()
    expect(screen.getByText('<img src=x onerror=alert(1)>')).toBeVisible()
    expect(container.querySelector('.session-history script, .session-history img')).toBeNull()
    expect(screen.queryByText(/DO_NOT_SHOW_RAW_ERROR/)).not.toBeInTheDocument()
    expect(screen.getByText('Gagal', { exact: true })).toBeVisible()
    await user.click(screen.getByRole('button', { name: 'Muat giliran berikutnya' }))
    expect(api.listTurns).toHaveBeenLastCalledWith('s1', 7)
    await waitFor(() =>
      expect(
        screen.queryByRole('button', { name: 'Muat giliran berikutnya' }),
      ).not.toBeInTheDocument(),
    )
    expect(screen.getByRole('button', { name: 'Kirim pesan' })).toBeDisabled()
  })
  it('creates explicitly read-only sessions and preserves the unsent draft', async () => {
    const api = bridge()
    vi.mocked(api.createSession).mockImplementation(async (input) => ({
      ...input,
      id: 'new-s',
      backend: 'text',
    }))
    const user = userEvent.setup()
    const { container } = render(<App bridge={api} />)
    await user.type(screen.getByRole('textbox', { name: 'Draf pesan' }), 'Tetap lokal')
    await user.click(screen.getByRole('button', { name: 'Buka navigasi' }))
    const newButton = await screen.findByRole('button', { name: 'Sesi baru' })
    await waitFor(() => expect(newButton).toBeEnabled())
    await user.click(newButton)
    await user.type(screen.getByRole('textbox', { name: 'Judul sesi' }), 'Sesi uji')
    await user.click(screen.getByRole('button', { name: 'Buat sesi' }))
    expect(api.createSession).toHaveBeenCalledWith({
      projectId: null,
      title: 'Sesi uji',
      locale: 'id',
      accessMode: 'read_only',
    })
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Sesi uji' })).toHaveAttribute(
        'aria-current',
        'true',
      ),
    )
    expect(container.querySelector('.main-scroll .session-history')).not.toBeInTheDocument()
    expect(screen.getByRole('textbox', { name: 'Draf pesan' })).toHaveValue('Tetap lokal')
    expect(api.listTurns).not.toHaveBeenCalled()
  })
  it('keeps existing empty sessions blank but still shows real history failures and stored messages', async () => {
    const api = bridge()
    const base = { projectId: null, locale: 'id', backend: 'text', accessMode: 'read_only' }
    vi.mocked(api.listSessions).mockResolvedValue([
      { ...base, id: 'full', title: 'Ada pesan' },
      { ...base, id: 'empty', title: 'Kosong' },
      { ...base, id: 'error', title: 'Bermasalah' },
    ])
    vi.mocked(api.listTurns).mockImplementation(async (id) => {
      if (id === 'error') throw { code: 'storage' }
      if (id === 'empty') return []
      return [
        {
          id: 't1',
          sessionId: 'full',
          ordinal: 1,
          state: 'completed',
          userText: 'Pesan tersimpan',
          assistantText: '',
          errorCode: null,
        },
      ]
    })
    const { container } = render(<App bridge={api} />)
    const user = userEvent.setup()
    await user.click(screen.getByRole('button', { name: 'Buka navigasi' }))
    await user.click(await screen.findByRole('button', { name: 'Ada pesan' }))
    expect(await screen.findByText('Pesan tersimpan')).toBeVisible()
    await user.click(screen.getByRole('button', { name: 'Kosong' }))
    await waitFor(() =>
      expect(container.querySelector('.main-scroll .session-history')).not.toBeInTheDocument(),
    )
    expect(screen.queryByRole('heading', { name: 'Kosong' })).not.toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Bermasalah' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('Preferensi lokal')
    expect(screen.getByRole('button', { name: 'Muat ulang riwayat' })).toBeEnabled()
  })
  it('wires the send/Stop/result UI to injected native tickets without rendering HTML or clearing a newer draft', async () => {
    const api = bridge()
    vi.mocked(api.providerStatus).mockResolvedValue({
      config: { preset: 'open_ai', model: 'test-model' },
      liveEnabled: true,
      blocked: false,
      closed: false,
      pendingTickets: 0,
      recoveredTurns: 0,
    })
    vi.mocked(api.listSessions).mockResolvedValue([
      {
        id: 's1',
        title: 'Chat test',
        projectId: null,
        locale: 'id',
        backend: 'text',
        accessMode: 'read_only',
      },
    ])
    let accepted!: (value: { sessionId: string; turnId: string }) => void
    vi.mocked(api.startTurn).mockReturnValue(
      new Promise((resolve) => {
        accepted = resolve
      }),
    )
    let finish!: (value: Awaited<ReturnType<WorkspaceBridge['pollTurn']>>) => void
    vi.mocked(api.pollTurn).mockReturnValue(
      new Promise((resolve) => {
        finish = resolve
      }),
    )
    const user = userEvent.setup()
    const { container } = render(<App bridge={api} />)
    await user.click(screen.getByRole('button', { name: 'Buka navigasi' }))
    await user.click(await screen.findByRole('button', { name: 'Chat test' }))
    const draft = screen.getByRole('textbox', { name: 'Draf pesan' })
    await user.type(draft, 'first prompt')
    await user.click(screen.getByRole('button', { name: 'Kirim pesan' }))
    await user.type(draft, ' changed')
    await act(async () => accepted({ sessionId: 's1', turnId: 't1' }))
    expect(draft).toHaveValue('first prompt changed')
    await user.click(await screen.findByRole('button', { name: 'Hentikan respons' }))
    expect(api.stopTurn).toHaveBeenCalledWith({ sessionId: 's1', turnId: 't1' })
    expect(screen.getByRole('button', { name: 'Hentikan respons' })).toBeVisible()
    await act(async () =>
      finish({
        events: [],
        outcome: {
          status: 'finished',
          turn: {
            id: 't1',
            sessionId: 's1',
            ordinal: 1,
            state: 'cancelled',
            userText: 'first prompt',
            assistantText: '<img src=x onerror=alert(1)>',
            errorCode: 'cancelled',
          },
        },
      }),
    )
    expect(await screen.findByText('<img src=x onerror=alert(1)>')).toBeVisible()
    expect(container.querySelector('.live-turn img')).toBeNull()
    await waitFor(() => expect(api.acknowledgeTurn).toHaveBeenCalledTimes(1))
    expect(api.startTurn).toHaveBeenCalledTimes(1)
    expect(draft).toHaveValue('first prompt changed')
  })
})
