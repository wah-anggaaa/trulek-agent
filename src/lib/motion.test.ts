import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  applyMotion,
  initMotion,
  installMotionPause,
  MOTION_FACTORS,
  MOTION_STORAGE_KEY,
  readMotion,
} from './motion'

afterEach(() => {
  localStorage.clear()
  document.documentElement.removeAttribute('data-motion')
  document.documentElement.removeAttribute('data-motion-paused')
  document.documentElement.style.removeProperty('--motion')
})

describe('motion preferences', () => {
  it('applies the speed factor to --motion and remembers the choice', () => {
    applyMotion('slow')
    expect(document.documentElement.style.getPropertyValue('--motion')).toBe(
      String(MOTION_FACTORS.slow),
    )
    expect(document.documentElement.dataset.motion).toBe('slow')
    expect(localStorage.getItem(MOTION_STORAGE_KEY)).toBe('slow')
    expect(readMotion()).toBe('slow')
    applyMotion('off')
    expect(document.documentElement.style.getPropertyValue('--motion')).toBe('0')
  })

  it('falls back to normal for missing or invalid stored values', () => {
    expect(readMotion()).toBe('normal')
    localStorage.setItem(MOTION_STORAGE_KEY, 'ludicrous')
    expect(readMotion()).toBe('normal')
  })

  it('restores the stored preference at init', () => {
    localStorage.setItem(MOTION_STORAGE_KEY, 'fast')
    initMotion()
    expect(document.documentElement.dataset.motion).toBe('fast')
  })

  it('pauses running animations while the page is hidden', () => {
    const cleanup = installMotionPause()
    expect(document.documentElement.hasAttribute('data-motion-paused')).toBe(false)
    vi.spyOn(document, 'hidden', 'get').mockReturnValue(true)
    document.dispatchEvent(new Event('visibilitychange'))
    expect(document.documentElement.dataset.motionPaused).toBe('true')
    vi.spyOn(document, 'hidden', 'get').mockReturnValue(false)
    document.dispatchEvent(new Event('visibilitychange'))
    expect(document.documentElement.hasAttribute('data-motion-paused')).toBe(false)
    cleanup()
  })
})
