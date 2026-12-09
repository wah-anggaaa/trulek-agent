import { afterEach, describe, expect, it, vi } from 'vitest'
import { createBridge } from './ipc'
const mocked = vi.hoisted(() => ({ native: false, invoke: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ isTauri: () => mocked.native, invoke: mocked.invoke }))
afterEach(() => {
  mocked.native = false
  mocked.invoke.mockReset()
  vi.unstubAllEnvs()
})
describe('IPC adapter contract (not native integration)', () => {
  it('uses only named commands and passes IDs/relative paths, never a renderer root', async () => {
    mocked.native = true
    const bridge = await createBridge()
    expect(bridge.environment).toBe('native')
    await bridge.snapshot()
    await bridge.pickWorkspace()
    await bridge.activateRecent('p1')
    await bridge.listDirectory('p1', 'src')
    await bridge.readText('p1', 'src/App.tsx')
    await bridge.setLocale('en')
    expect(mocked.invoke.mock.calls).toEqual([
      ['snapshot'],
      ['pick_workspace'],
      ['activate_recent', { id: 'p1' }],
      ['list_directory', { projectId: 'p1', path: 'src' }],
      ['read_text', { projectId: 'p1', path: 'src/App.tsx' }],
      ['set_locale', { locale: 'en' }],
    ])
  })
  it('fails closed in a production browser even when the fixture flag is set', async () => {
    vi.stubEnv('DEV', false)
    vi.stubEnv('VITE_ENABLE_PREVIEW_FIXTURES', '1')
    const bridge = await createBridge()
    expect(bridge.environment).toBe('unavailable')
    await expect(bridge.pickWorkspace()).rejects.toEqual({ code: 'unavailable' })
    await expect(bridge.readText('any', 'secret')).rejects.toEqual({ code: 'unavailable' })
    expect(mocked.invoke).not.toHaveBeenCalled()
  })
  it('enables synthetic data only in explicitly opted-in development', async () => {
    vi.stubEnv('DEV', true)
    vi.stubEnv('VITE_ENABLE_PREVIEW_FIXTURES', '1')
    const bridge = await createBridge()
    expect(bridge.environment).toBe('fixture')
    expect((await bridge.snapshot()).projects).toEqual([])
    const project = await bridge.pickWorkspace()
    expect((await bridge.readText(project!.id, 'README.md')).content).toContain('synthetic data')
    expect(mocked.invoke).not.toHaveBeenCalled()
  })
})
