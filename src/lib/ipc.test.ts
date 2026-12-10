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
    await bridge.providerStatus()
    await bridge.setProviderConfig({ preset: 'deep_seek', model: 'model-id' })
    await bridge.clearProviderConfig()
    await bridge.createSession({
      projectId: null,
      title: 'Test',
      locale: 'en',
      accessMode: 'read_only',
    })
    await bridge.listSessions('p1', 50)
    await bridge.listTurns('s1', 20)
    expect(mocked.invoke.mock.calls).toEqual([
      ['snapshot'],
      ['pick_workspace'],
      ['activate_recent', { id: 'p1' }],
      ['list_directory', { projectId: 'p1', path: 'src' }],
      ['read_text', { projectId: 'p1', path: 'src/App.tsx' }],
      ['set_locale', { locale: 'en' }],
      ['provider_status'],
      ['set_provider_config', { preset: 'deep_seek', model: 'model-id' }],
      ['clear_provider_config'],
      ['create_session', { projectId: null, title: 'Test', locale: 'en', accessMode: 'read_only' }],
      ['list_sessions', { projectId: 'p1', offset: 50 }],
      ['list_turns', { sessionId: 's1', afterOrdinal: 20 }],
    ])
  })
  it('fails closed in a production browser even when the fixture flag is set', async () => {
    vi.stubEnv('DEV', false)
    vi.stubEnv('VITE_ENABLE_PREVIEW_FIXTURES', '1')
    const bridge = await createBridge()
    expect(bridge.environment).toBe('unavailable')
    await expect(bridge.pickWorkspace()).rejects.toEqual({ code: 'unavailable' })
    await expect(bridge.readText('any', 'secret')).rejects.toEqual({ code: 'unavailable' })
    await expect(bridge.providerStatus()).rejects.toEqual({ code: 'unavailable' })
    await expect(bridge.setProviderConfig({ preset: 'open_ai', model: 'id' })).rejects.toEqual({
      code: 'unavailable',
    })
    await expect(
      bridge.createSession({ projectId: null, title: 'a', locale: 'en', accessMode: 'read_only' }),
    ).rejects.toEqual({ code: 'unavailable' })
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
  it('keeps preview metadata and sessions isolated in memory, without fabricated turns or live transport', async () => {
    vi.stubEnv('DEV', true)
    vi.stubEnv('VITE_ENABLE_PREVIEW_FIXTURES', '1')
    const bridge = await createBridge()
    await bridge.setProviderConfig({ preset: 'deep_seek', model: 'model-id' })
    expect((await bridge.providerStatus()).liveEnabled).toBe(false)
    const session = await bridge.createSession({
      projectId: null,
      title: 'Test',
      locale: 'en',
      accessMode: 'read_only',
    })
    expect(await bridge.listTurns(session.id, 0)).toEqual([])
    expect(await bridge.listSessions(null, 0)).toHaveLength(1)
    const fresh = await createBridge()
    expect((await fresh.providerStatus()).config).toBeNull()
    expect(await fresh.listSessions(null, 0)).toEqual([])
    await expect(
      bridge.setProviderConfig({ preset: 'open_ai', model: 'https://host' }),
    ).rejects.toEqual({ code: 'invalid_request' })
    expect(mocked.invoke).not.toHaveBeenCalled()
  })
})
