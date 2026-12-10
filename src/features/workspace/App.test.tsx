import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest'
import { App } from '../../App'
import type { WorkspaceBridge, Project } from '../../lib/contracts'

const project: Project = { id: 'p1', name: 'loka-site', path: '/sample/loka-site' }
function bridge(): WorkspaceBridge {
  return {
    environment: 'native',
    snapshot: vi.fn().mockResolvedValue({ locale: 'id', projects: [], lastProjectId: null }),
    pickWorkspace: vi.fn().mockResolvedValue(project),
    activateRecent: vi.fn().mockResolvedValue(project),
    listDirectory: vi
      .fn()
      .mockResolvedValue([{ name: 'README.md', path: 'README.md', kind: 'file' }]),
    readText: vi.fn().mockResolvedValue({
      path: 'README.md',
      content: '<script>alert("not html")</script>',
      bytes: 40,
    }),
    setLocale: vi.fn().mockResolvedValue(undefined),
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

  it('keeps the initial center empty with folder access in the composer and panels folded', async () => {
    const api = bridge()
    const { container } = render(<App bridge={api} />)
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Buka folder proyek' })).toBeEnabled(),
    )
    expect(container.querySelector('.main-scroll')).toBeEmptyDOMElement()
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
    expect(container.querySelector('.main-scroll')).toBeEmptyDOMElement()
    await user.click(screen.getByRole('button', { name: 'Buka navigasi' }))
    await user.click(
      within(screen.getByRole('complementary')).getByRole('button', { name: 'Pengaturan' }),
    )
    await user.selectOptions(within(screen.getByRole('dialog')).getByRole('combobox'), 'en')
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
      within(screen.getByRole('complementary')).getByRole('button', { name: 'Pengaturan' }),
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
    expect(screen.getByRole('tab', { name: /Perubahan/ })).toBeDisabled()
    expect(screen.getByRole('tab', { name: /Preview/ })).toBeDisabled()
    expect(screen.getByRole('tab', { name: /Aktivitas/ })).toBeDisabled()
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
    await user.selectOptions(within(modal).getByRole('combobox'), 'en')
    await waitFor(() => expect(api.setLocale).toHaveBeenCalledWith('en'))
    await waitFor(() => expect(document.documentElement.lang).toBe('en'))
    vi.mocked(api.setLocale).mockRejectedValue({
      code: 'storage',
      message: 'never-show-this-secret',
    })
    await user.selectOptions(within(modal).getByRole('combobox'), 'id')
    expect(await within(modal).findByRole('alert')).toHaveTextContent(
      'Local preferences could not be saved',
    )
    expect(document.documentElement.lang).toBe('en')
    expect(screen.queryByText(/never-show-this-secret/)).not.toBeInTheDocument()
    await user.click(within(modal).getByRole('button', { name: 'Close settings' }))
    expect(trigger).toHaveFocus()
    expect(modal).not.toHaveAttribute('open')
  })
})
