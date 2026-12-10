import { act, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import { ModelCatalog } from './ModelCatalog'
const policy = { enabled: true, maxBytes: 2560, backend: 'windows_credential_manager' as const }
function setup() {
  return {
    bridge: {
      ...createPreviewBridge(),
      environment: 'native' as const,
      credentialPolicy: vi.fn().mockResolvedValue(policy),
      fetchModels: vi.fn().mockResolvedValue(['z-model', 'a-model', 'a-model']),
    },
    preset: 'open_ai' as const,
    selectedModel: '',
    locale: 'id' as const,
    disabled: false,
    onSelect: vi.fn(),
    onBusy: vi.fn(),
  }
}
async function fetchButton() {
  const button = screen.getByRole('button', { name: 'Ambil daftar model' })
  await waitFor(() => expect(button).toBeEnabled())
  return button
}
describe('provider catalog (synthetic IPC; no live provider)', () => {
  it('fetches only on explicit action, deduplicates/sorts and selects without saving or activating chat', async () => {
    const p = setup(),
      user = userEvent.setup()
    render(<ModelCatalog {...p} />)
    const button = await fetchButton()
    expect(p.bridge.fetchModels).not.toHaveBeenCalled()
    await user.click(button)
    expect(p.bridge.fetchModels).toHaveBeenCalledExactlyOnceWith('open_ai')
    expect(screen.getAllByRole('option').map((el) => el.textContent)).toEqual([
      'Pilih model…',
      'a-model',
      'z-model',
    ])
    await user.selectOptions(screen.getByRole('combobox'), 'z-model')
    expect(p.onSelect).toHaveBeenCalledWith('z-model')
    expect(screen.getByRole('status')).toHaveTextContent(
      'bukan verifikasi dukungan chat atau tools',
    )
    expect(p.onBusy.mock.calls).toEqual([[true], [false]])
  })
  it('removes old results on a failed refresh, renders safe errors and never retries automatically', async () => {
    const p = setup(),
      user = userEvent.setup()
    render(<ModelCatalog {...p} />)
    await user.click(await fetchButton())
    p.bridge.fetchModels.mockRejectedValue({
      code: 'provider_auth',
      message: 'PRIVATE_KEY_AND_BODY',
    })
    await user.click(await fetchButton())
    expect(screen.queryByRole('combobox')).not.toBeInTheDocument()
    expect(screen.getByRole('alert')).not.toHaveTextContent('PRIVATE_KEY_AND_BODY')
    expect(p.bridge.fetchModels).toHaveBeenCalledTimes(2)
    expect(p.onSelect).not.toHaveBeenCalled()
  })
  it('distinguishes an empty catalog from errors and rejects malformed or oversized IPC results', async () => {
    const p = setup(),
      user = userEvent.setup()
    p.bridge.fetchModels.mockResolvedValue([])
    render(<ModelCatalog {...p} />)
    await user.click(await fetchButton())
    expect(screen.getByRole('status')).toHaveTextContent('tidak mengembalikan ID model')
    for (const result of [['https://evil'], ['x'.repeat(129)], Array(1025).fill('model')]) {
      p.bridge.fetchModels.mockResolvedValue(result)
      await user.click(await fetchButton())
      expect(screen.getByRole('alert')).toHaveTextContent('Respons provider')
      expect(screen.queryByRole('combobox')).not.toBeInTheDocument()
    }
  })
  it('does not fetch when capability is revoked, or when using Linux/preview', async () => {
    const p = setup(),
      user = userEvent.setup()
    p.bridge.credentialPolicy
      .mockResolvedValueOnce(policy)
      .mockResolvedValue({ ...policy, enabled: false })
    const view = render(<ModelCatalog {...p} />)
    await user.click(await fetchButton())
    expect(p.bridge.fetchModels).not.toHaveBeenCalled()
    view.unmount()
    render(<ModelCatalog {...p} bridge={{ ...p.bridge, environment: 'fixture' }} />)
    expect(screen.getByRole('button')).toBeDisabled()
    expect(p.bridge.fetchModels).not.toHaveBeenCalled()
  })
  it('admits one request and ignores a late response after provider scope unmounts', async () => {
    const p = setup(),
      user = userEvent.setup()
    let resolve!: (ids: string[]) => void
    p.bridge.fetchModels.mockReturnValue(
      new Promise((r) => {
        resolve = r
      }),
    )
    const view = render(<ModelCatalog {...p} />)
    await user.dblClick(await fetchButton())
    expect(p.bridge.fetchModels).toHaveBeenCalledTimes(1)
    expect(screen.getByRole('button')).toBeDisabled()
    view.unmount()
    await act(async () => resolve(['old-provider-model']))
    expect(p.onSelect).not.toHaveBeenCalled()
    expect(p.onBusy).toHaveBeenLastCalledWith(false)
  })
})
