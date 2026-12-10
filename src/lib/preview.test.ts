import { expect, it } from 'vitest'
import { createPreviewBridge } from './preview'

it('simulates ordered polling, preserves partial output after Stop, and reopens scoped history', async () => {
  let now = 0
  const bridge = createPreviewBridge(true, () => now)
  const project = await bridge.pickWorkspace()
  if (!project) throw new Error('missing sample project')
  const [session] = await bridge.listSessions(project.id, 0)
  const file = await bridge.readText(project.id, 'README.md')
  const text = `Explain this file\n${JSON.stringify([{ name: file.path, content: file.content }])}`
  const ticket = await bridge.startTurn(session.id, text)
  await expect(bridge.pendingTurns()).resolves.toEqual([ticket])
  await expect(bridge.acknowledgeTurn(ticket)).rejects.toMatchObject({ code: 'invalid_state' })
  await expect(bridge.pollTurn(ticket)).resolves.toMatchObject({
    events: [{ sequence: 1, kind: { type: 'turn_started' } }],
    outcome: null,
  })
  now = 360
  const partial = await bridge.pollTurn(ticket)
  expect(partial.events.map((event) => event.sequence)).toEqual([2, 3])
  expect(partial.outcome).toBeNull()
  await expect(bridge.stopTurn({ ...ticket, sessionId: 'other' })).resolves.toBe(false)
  await expect(bridge.stopTurn(ticket)).resolves.toBe(true)
  now += 10_000
  const cancelled = await bridge.pollTurn(ticket)
  expect(cancelled).toMatchObject({
    events: [],
    outcome: {
      status: 'finished',
      turn: {
        state: 'cancelled',
        assistantText: 'Simulasi (bukan jawaban AI): README.md'.slice(0, 32),
      },
    },
  })
  await bridge.acknowledgeTurn(ticket)
  await expect(bridge.pendingTurns()).resolves.toEqual([])
  await expect(bridge.listTurns(session.id, 0)).resolves.toEqual([
    cancelled.outcome?.status === 'finished' && cancelled.outcome.turn,
  ])
  const next = await bridge.startTurn(session.id, text)
  now += 10_000
  await expect(bridge.pollTurn(next)).resolves.toMatchObject({
    outcome: {
      status: 'finished',
      turn: { state: 'completed', ordinal: 2, assistantText: expect.stringContaining('README.md') },
    },
  })
  await expect(bridge.listTurns(session.id, 1)).resolves.toMatchObject([{ id: next.turnId }])
})

it('rejects a stale proposal, duplicate application and cross-session use, without touching another preview', async () => {
  let now = 0
  const bridge = createPreviewBridge(true, () => now)
  const separateBridge = createPreviewBridge(true)
  const project = await bridge.pickWorkspace()
  await separateBridge.pickWorkspace()
  if (!project) throw new Error('missing sample project')
  const [session] = await bridge.listSessions(project.id, 0)
  const original = await bridge.readText(project.id, 'README.md')
  async function propose() {
    const ticket = await bridge.startTurn(session.id, '/diff Rename the title')
    await expect(bridge.pollTurn(ticket)).resolves.toMatchObject({ demoReadPath: 'README.md' })
    await expect(bridge.applyDemoDiff?.(ticket)).resolves.toBe('unavailable')
    await expect(bridge.decideDemoRead?.(ticket, true)).resolves.toBe(true)
    await expect(bridge.applyDemoDiff?.(ticket)).resolves.toBe('unavailable')
    now += 10_000
    await expect(bridge.pollTurn(ticket)).resolves.toMatchObject({
      demoDiff: { path: 'README.md' },
    })
    await bridge.acknowledgeTurn(ticket)
    return ticket
  }
  const first = await propose()
  const second = await propose()
  await expect(bridge.readText(project.id, 'README.md')).resolves.toEqual(original)
  await expect(bridge.checkDemoDiff?.(first)).resolves.toBe('unavailable')
  await expect(bridge.applyDemoDiff?.({ ...first, sessionId: 'other' })).resolves.toBe(
    'unavailable',
  )
  await expect(bridge.applyDemoDiff?.(first)).resolves.toBe('applied')
  await expect(bridge.applyDemoDiff?.(first)).resolves.toBe('unavailable')
  await expect(bridge.applyDemoDiff?.(second)).resolves.toBe('stale')
  await expect(bridge.checkDemoDiff?.(second)).resolves.toBe('unavailable')
  await expect(bridge.checkDemoDiff?.(first)).resolves.toBe('passed')
  await expect(bridge.readText(project.id, 'README.md')).resolves.toMatchObject({
    content: expect.stringMatching(/^# Loka Studio\n/),
  })
  await expect(separateBridge.readText(project.id, 'README.md')).resolves.toEqual(original)
})
