const KEY = 'trulek.notifications'

// OS notifications are opt-in and additive: the wrapper never throws and never
// fabricates delivery, so tests can stub `Notification` and assert real calls.
export function notificationsEnabled(): boolean {
  try {
    return localStorage.getItem(KEY) === 'on'
  } catch {
    return false
  }
}

export function setNotificationsEnabled(enabled: boolean): void {
  try {
    if (enabled) localStorage.setItem(KEY, 'on')
    else localStorage.removeItem(KEY)
  } catch {
    // Storage can be unavailable; the toggle stays session-local then.
  }
  if (enabled && typeof Notification !== 'undefined') {
    try {
      void Notification.requestPermission()
    } catch {
      // Permission prompts can be unavailable; delivery checks stay authoritative.
    }
  }
}

export function notify(title: string, body?: string): boolean {
  if (!notificationsEnabled()) return false
  if (typeof Notification === 'undefined') return false
  if (Notification.permission !== 'granted') return false
  try {
    new Notification(title, body ? { body } : undefined)
    return true
  } catch {
    return false
  }
}
