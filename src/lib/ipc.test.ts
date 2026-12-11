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
    await bridge.credentialPolicy()
    await bridge.replaceProviderKey('open_ai', 'synthetic-ipc-contract')
    await bridge.deleteProviderKey('deep_seek')
    await bridge.fetchModels('deep_seek')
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
    await bridge.startTurn('s1', 'test input')
    const projectFile = { projectId: 'p1', path: 'README.md', content: 'reviewed snapshot' }
    await bridge.startTurn('s1', 'Explain', projectFile)
    await bridge.pollTurn({ sessionId: 's1', turnId: 't1' })
    await bridge.stopTurn({ sessionId: 's1', turnId: 't1' })
    await bridge.acknowledgeTurn({ sessionId: 's1', turnId: 't1' })
    await bridge.pendingTurns()
    expect(mocked.invoke.mock.calls).toEqual([
      ['snapshot'],
      ['pick_workspace'],
      ['activate_recent', { id: 'p1' }],
      ['list_directory', { projectId: 'p1', path: 'src' }],
      ['read_text', { projectId: 'p1', path: 'src/App.tsx' }],
      ['set_locale', { locale: 'en' }],
      ['credential_policy'],
      ['replace_provider_key', { preset: 'open_ai', key: 'synthetic-ipc-contract' }],
      ['delete_provider_key', { preset: 'deep_seek' }],
      ['fetch_provider_models', { preset: 'deep_seek' }],
      ['provider_status'],
      ['set_provider_config', { preset: 'deep_seek', model: 'model-id' }],
      ['clear_provider_config'],
      ['create_session', { projectId: null, title: 'Test', locale: 'en', accessMode: 'read_only' }],
      ['list_sessions', { projectId: 'p1', offset: 50 }],
      ['list_turns', { sessionId: 's1', afterOrdinal: 20 }],
      ['start_turn', { sessionId: 's1', text: 'test input' }],
      ['start_turn', { sessionId: 's1', text: 'Explain', projectFile }],
      ['poll_turn', { sessionId: 's1', turnId: 't1' }],
      ['stop_turn', { sessionId: 's1', turnId: 't1' }],
      ['acknowledge_turn', { sessionId: 's1', turnId: 't1' }],
      ['pending_turns'],
    ])
  })
  it('opts in explicitly and sends consent IDs, never a renderer-selected file path', async () => {
    mocked.native = true
    const bridge = await createBridge()
    await bridge.startTurn('s1', 'Explain project', undefined, true)
    await bridge.startTurn('s1', 'Propose change', undefined, true, true)
    await bridge.decideProjectRead!({ sessionId: 's1', turnId: 't1' }, 'request-1', true)
    expect(mocked.invoke.mock.calls).toEqual([
      ['start_turn', { sessionId: 's1', text: 'Explain project', requestProjectRead: true }],
      [
        'start_turn',
        {
          sessionId: 's1',
          text: 'Propose change',
          requestProjectRead: true,
          requestChangeReview: true,
        },
      ],
      [
        'decide_project_read',
        { sessionId: 's1', turnId: 't1', requestId: 'request-1', approve: true },
      ],
    ])
  })
  it('preflights a stored proposal with IDs only and no renderer file bytes', async () => {
    mocked.native = true
    const api = await createBridge()
    await api.preflightChangeReview!({ sessionId: 's1', turnId: 't1' }, 'r1')
    expect(mocked.invoke.mock.calls).toEqual([
      ['preflight_change_review', { sessionId: 's1', turnId: 't1', proposalId: 'r1' }],
    ])
  })
  it('fetches and decides stored reviews using IDs only, never replacement bytes or paths', async () => {
    mocked.native = true
    const api = await createBridge()
    const ticket = { sessionId: 's1', turnId: 't1' }
    await api.getChangeReview!(ticket)
    await api.decideChangeReview!(ticket, 'proposal-1', true)
    expect(mocked.invoke.mock.calls).toEqual([
      ['get_change_review', ticket],
      ['decide_change_review', { ...ticket, proposalId: 'proposal-1', accept: true }],
    ])
  })
  it('uses a server-issued one-shot Apply request and never sends replacement bytes', async () => {
    mocked.native = true
    const api = await createBridge()
    const request = {
      requestId: 'r-1',
      proposalId: 'proposal-1',
      sessionId: 's1',
      turnId: 't1',
      projectId: 'p1',
      path: 'src/App.tsx',
    }
    await api.requestChangeApply!({ sessionId: 's1', turnId: 't1' }, 'proposal-1')
    await api.decideChangeApply!(request, true)
    expect(mocked.invoke.mock.calls).toEqual([
      ['request_change_apply', { sessionId: 's1', turnId: 't1', proposalId: 'proposal-1' }],
      ['decide_change_apply', { request, approve: true }],
    ])
  })
  it('preserves directory truncation and skipped-entry metadata', async () => {
    mocked.native = true
    const listing = { entries: [], truncated: true, skippedEntries: 3 }
    mocked.invoke.mockResolvedValueOnce(listing)
    const bridge = await createBridge()
    expect(await bridge.listDirectory('p1', 'large')).toEqual(listing)
    expect(mocked.invoke).toHaveBeenCalledExactlyOnceWith('list_directory', {
      projectId: 'p1',
      path: 'large',
    })
  })
  it('uses backend-owned activity read/clear commands without renderer log payloads', async () => {
    mocked.native = true
    const api = await createBridge()
    await api.getActivity()
    await api.clearActivity()
    expect(mocked.invoke.mock.calls).toEqual([['get_activity'], ['clear_activity']])
  })
  it('passes custom metadata explicitly without changing key targets to model IDs', async () => {
    mocked.native = true
    const bridge = await createBridge(),
      custom = { name: 'Gateway', baseUrl: 'https://api.example.com/v1' }
    await bridge.replaceProviderKey('custom', 'synthetic-custom', custom)
    await bridge.fetchModels('custom', custom)
    await bridge.deleteProviderKey('custom', custom)
    await bridge.setProviderConfig({ preset: 'custom', model: 'gateway-model', custom })
    expect(mocked.invoke.mock.calls).toEqual([
      ['replace_provider_key', { preset: 'custom', key: 'synthetic-custom', custom }],
      ['fetch_provider_models', { preset: 'custom', custom }],
      ['delete_provider_key', { preset: 'custom', custom }],
      ['set_provider_config', { preset: 'custom', model: 'gateway-model', custom }],
    ])
  })
  it('uses narrow shell preference and native picker commands without executing probes', async () => {
    mocked.native = true
    const bridge = await createBridge()
    const preferences = {
      terminal: { shell: 'custom' as const, path: '/bin/bash', dialect: 'posix' as const },
      agent: { shell: 'auto' as const },
    }
    await bridge.shellSettings()
    await bridge.pickShellExecutable()
    await bridge.setShellPreferences(preferences)
    expect(mocked.invoke.mock.calls).toEqual([
      ['shell_settings'],
      ['pick_shell_executable'],
      ['set_shell_preferences', { preferences }],
    ])
  })
  it('uses only scoped user-terminal and read-only inspection/preview commands', async () => {
    mocked.native = true
    const bridge = await createBridge()
    await bridge.terminalStart('p1', null, 80, 24, true)
    await bridge.terminalList()
    await bridge.terminalPoll('pty1', 32)
    await bridge.terminalInput('pty1', 'synthetic keystrokes')
    await bridge.terminalResize('pty1', 100, 30)
    await bridge.terminalClose('pty1')
    await bridge.projectChanges('p1')
    await bridge.openProjectPreview('p1', 5173)
    expect(mocked.invoke.mock.calls).toEqual([
      ['terminal_start', { projectId: 'p1', selection: null, cols: 80, rows: 24, confirmed: true }],
      ['terminal_list'],
      ['terminal_poll', { id: 'pty1', cursor: 32 }],
      ['terminal_input', { id: 'pty1', data: 'synthetic keystrokes' }],
      ['terminal_resize', { id: 'pty1', cols: 100, rows: 30 }],
      ['terminal_close', { id: 'pty1' }],
      ['project_changes', { projectId: 'p1' }],
      ['open_project_preview', { projectId: 'p1', port: 5173 }],
    ])
  })
  it('fails closed in a production browser even when the fixture flag is set', async () => {
    vi.stubEnv('DEV', false)
    vi.stubEnv('VITE_ENABLE_PREVIEW_FIXTURES', '1')
    const bridge = await createBridge()
    expect(bridge.environment).toBe('unavailable')
    await expect(bridge.terminalStart('p1', null, 80, 24, true)).rejects.toEqual({
      code: 'unavailable',
    })
    await expect(bridge.projectChanges('p1')).rejects.toEqual({ code: 'unavailable' })
    await expect(bridge.openProjectPreview('p1', 5173)).rejects.toEqual({ code: 'unavailable' })
    await expect(bridge.fetchModels('open_ai')).rejects.toEqual({ code: 'unavailable' })
    await expect(bridge.pickWorkspace()).rejects.toEqual({ code: 'unavailable' })
    await expect(bridge.readText('any', 'secret')).rejects.toEqual({ code: 'unavailable' })
    await expect(bridge.providerStatus()).rejects.toEqual({ code: 'unavailable' })
    await expect(bridge.setProviderConfig({ preset: 'open_ai', model: 'id' })).rejects.toEqual({
      code: 'unavailable',
    })
    await expect(
      bridge.createSession({ projectId: null, title: 'a', locale: 'en', accessMode: 'read_only' }),
    ).rejects.toEqual({ code: 'unavailable' })
    await expect(bridge.startTurn('s1', 'test')).rejects.toEqual({ code: 'unavailable' })
    await expect(bridge.pendingTurns()).rejects.toEqual({ code: 'unavailable' })
    await expect(bridge.replaceProviderKey('open_ai', 'synthetic-no-store')).rejects.toEqual({
      code: 'unavailable',
    })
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
    expect((await bridge.credentialPolicy()).enabled).toBe(false)
    await expect(bridge.replaceProviderKey('open_ai', 'synthetic-no-store')).rejects.toEqual({
      code: 'credential_unavailable',
    })
    await expect(bridge.deleteProviderKey('open_ai')).rejects.toEqual({
      code: 'credential_unavailable',
    })
    await expect(bridge.startTurn('s1', 'test')).rejects.toEqual({ code: 'provider_unavailable' })
    expect(await bridge.pendingTurns()).toEqual([])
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
