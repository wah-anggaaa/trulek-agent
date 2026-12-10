import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import { validCredential, type CredentialPolicy, type WorkspaceBridge } from '../../lib/contracts'
import { CredentialControls } from './CredentialControls'
const policy: CredentialPolicy = {
  enabled: true,
  maxBytes: 2560,
  backend: 'windows_credential_manager',
}
function deferred<T>() {
  let resolve!: (value: T) => void
  const promise = new Promise<T>((r) => {
    resolve = r
  })
  return { resolve, promise }
}
function api(): WorkspaceBridge {
  return {
    ...createPreviewBridge(),
    environment: 'native',
    credentialPolicy: vi.fn().mockResolvedValue(policy),
    replaceProviderKey: vi.fn().mockResolvedValue(undefined),
    deleteProviderKey: vi.fn().mockResolvedValue(undefined),
  }
}
function props(bridge = api()) {
  return {
    bridge,
    open: true,
    disabled: false,
    locale: 'id' as const,
    preset: 'open_ai' as const,
    onInvalidate: vi.fn(),
    onBusy: vi.fn(),
  }
}
async function field() {
  const input = screen.getByLabelText('API Key')
  await waitFor(() => expect(input).toBeEnabled())
  return input
}
describe('write/delete-only credentials (synthetic IPC; never real keys)', () => {
  it('validates exact ASCII/byte limits without trimming; preview and Linux cannot submit', async () => {
    expect(validCredential('x'.repeat(2560))).toBe(true)
    for (const key of ['', 'x'.repeat(2561), 'bad key', 'bad\n', 'é', 'bad\0'])
      expect(validCredential(key)).toBe(false)
    const bridge = api(),
      p = props(bridge)
    const view = render(<CredentialControls {...p} />)
    await field()
    view.unmount()
    vi.mocked(bridge.credentialPolicy).mockResolvedValue({
      ...policy,
      enabled: false,
      backend: 'linux_review_required',
    })
    const linux = render(<CredentialControls {...p} />)
    expect(await screen.findByText(/Penyimpanan API key di Linux/)).toBeVisible()
    expect(screen.getByLabelText('API Key')).toBeDisabled()
    linux.unmount()
    render(<CredentialControls {...props({ ...bridge, environment: 'fixture' })} />)
    expect(await screen.findByText(/Penyimpanan API key memerlukan/)).toBeVisible()
    expect(screen.getByLabelText('API Key')).toBeDisabled()
    expect(bridge.replaceProviderKey).not.toHaveBeenCalled()
  })
  it('clears before invoking, admits one write and reports only OS acknowledgment, never readiness', async () => {
    const p = props(),
      pending = deferred<void>()
    vi.mocked(p.bridge.replaceProviderKey).mockReturnValue(pending.promise)
    render(<CredentialControls {...p} />)
    const input = await field(),
      user = userEvent.setup()
    await user.type(input, 'synthetic-unit-key')
    const save = screen.getByRole('button', { name: 'Simpan API Key' })
    await user.dblClick(save)
    await waitFor(() => expect(p.bridge.replaceProviderKey).toHaveBeenCalledTimes(1))
    expect(input).toHaveValue('')
    expect(p.bridge.replaceProviderKey).toHaveBeenCalledWith('open_ai', 'synthetic-unit-key')
    expect(p.onInvalidate).toHaveBeenCalledTimes(1)
    await act(async () => pending.resolve())
    expect(await screen.findByRole('status')).toHaveTextContent(
      'kirim pesan untuk mencoba provider',
    )
    expect(document.body.textContent).not.toContain('synthetic-unit-key')
  })
  it('requires scoped delete confirmation and never calls delete on cancel', async () => {
    const p = props(),
      user = userEvent.setup()
    render(<CredentialControls {...p} preset="deep_seek" />)
    await field()
    await user.click(screen.getByRole('button', { name: 'Hapus API Key' }))
    expect(p.bridge.deleteProviderKey).not.toHaveBeenCalled()
    await user.click(screen.getByRole('button', { name: 'Batal' }))
    expect(p.bridge.deleteProviderKey).not.toHaveBeenCalled()
    await user.click(screen.getByRole('button', { name: 'Hapus API Key' }))
    await user.click(screen.getByRole('button', { name: 'Ya, hapus API Key' }))
    expect(p.bridge.deleteProviderKey).toHaveBeenCalledWith('deep_seek')
    expect(await screen.findByRole('status')).toHaveTextContent(
      'Konfigurasi model dan riwayat tidak diubah',
    )
  })
  it('clears failed input and shows safe uncertain-write errors without retrying', async () => {
    const p = props(),
      user = userEvent.setup()
    vi.mocked(p.bridge.replaceProviderKey).mockRejectedValue({
      code: 'credential_denied',
      message: 'RAW_PRIVATE_ERROR',
    })
    render(<CredentialControls {...p} />)
    const input = await field()
    await user.type(input, 'synthetic-denied')
    await user.click(screen.getByRole('button', { name: 'Simpan API Key' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('Akses API key ditolak oleh sistem')
    expect(screen.getByRole('alert')).toHaveTextContent('Tidak ada percobaan ulang otomatis')
    expect(input).toHaveValue('')
    expect(screen.queryByRole('status')).not.toBeInTheDocument()
    expect(document.body.textContent).not.toContain('RAW_PRIVATE_ERROR')
    expect(p.bridge.replaceProviderKey).toHaveBeenCalledTimes(1)
  })
  it('revalidates capability before sending and fails closed if policy was revoked', async () => {
    const p = props(),
      user = userEvent.setup()
    vi.mocked(p.bridge.credentialPolicy)
      .mockResolvedValueOnce(policy)
      .mockResolvedValue({ ...policy, enabled: false })
    render(<CredentialControls {...p} />)
    const input = await field()
    await user.type(input, 'synthetic-revoked')
    await user.click(screen.getByRole('button', { name: 'Simpan API Key' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('tidak tersedia')
    expect(input).toHaveValue('')
    expect(p.bridge.replaceProviderKey).not.toHaveBeenCalled()
  })
  it('clears detached DOM input and never sends after closing during policy revalidation', async () => {
    const p = props(),
      pending = deferred<CredentialPolicy>(),
      user = userEvent.setup()
    vi.mocked(p.bridge.credentialPolicy)
      .mockResolvedValueOnce(policy)
      .mockReturnValueOnce(pending.promise)
    const view = render(<CredentialControls {...p} />)
    const input = await field()
    fireEvent.change(input, { target: { value: 'synthetic-no-late-send' } })
    await user.click(screen.getByRole('button', { name: 'Simpan API Key' }))
    view.unmount()
    expect(input).toHaveValue('')
    await act(async () => pending.resolve(policy))
    expect(p.bridge.replaceProviderKey).not.toHaveBeenCalled()
  })
  it('allows invalid or whitespace-only input to be discarded without sending it', async () => {
    const p = props(),
      user = userEvent.setup()
    render(<CredentialControls {...p} />)
    const input = await field()
    fireEvent.change(input, { target: { value: '  invalid secret  ' } })
    expect(screen.getByRole('button', { name: 'Simpan API Key' })).toBeDisabled()
    await user.click(screen.getByRole('button', { name: 'Kosongkan isian' }))
    expect(input).toHaveValue('')
    expect(p.bridge.replaceProviderKey).not.toHaveBeenCalled()
  })
})
