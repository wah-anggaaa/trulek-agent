import { afterEach, describe, expect, it, vi } from 'vitest'
import { notify, notificationsEnabled, setNotificationsEnabled } from './notify'

function stubNotification() {
  const created: { title: string; options?: { body?: string } }[] = []
  class FakeNotification {
    static permission = 'granted'
    static requestPermission = vi.fn().mockResolvedValue('granted')
    constructor(title: string, options?: { body?: string }) {
      created.push({ title, options })
    }
  }
  vi.stubGlobal('Notification', FakeNotification)
  return created
}

afterEach(() => {
  vi.unstubAllGlobals()
  localStorage.clear()
})

describe('os notification wrapper (stubbed Notification, never real)', () => {
  it('stays silent until the user turns the toggle on', () => {
    const created = stubNotification()
    expect(notificationsEnabled()).toBe(false)
    expect(notify('Tugas selesai')).toBe(false)
    expect(created).toEqual([])
    setNotificationsEnabled(true)
    expect(notificationsEnabled()).toBe(true)
    expect(notify('Tugas selesai', 'ringkasan')).toBe(true)
    expect(created).toEqual([{ title: 'Tugas selesai', options: { body: 'ringkasan' } }])
    setNotificationsEnabled(false)
    expect(notify('Tugas selesai')).toBe(false)
    expect(created).toHaveLength(1)
  })

  it('requests permission when enabling and respects a denial', () => {
    const created = stubNotification()
    setNotificationsEnabled(true)
    expect(Notification.requestPermission).toHaveBeenCalledTimes(1)
    vi.stubGlobal(
      'Notification',
      class Denied {
        static permission = 'denied'
        constructor() {
          created.push({ title: 'never' })
        }
      },
    )
    expect(notify('Tugas selesai')).toBe(false)
    expect(created).toEqual([])
  })

  it('never throws when the platform has no Notification at all', () => {
    vi.stubGlobal('Notification', undefined)
    setNotificationsEnabled(true)
    expect(notify('Tugas selesai')).toBe(false)
  })
})
