// One source of truth for animation speed. The chosen factor multiplies every
// animation/transition duration through the CSS variable --motion, so a single
// write here slows, stops, or quickens the whole interface.
export type MotionSpeed = 'fast' | 'normal' | 'slow' | 'off'

export const MOTION_FACTORS: Record<MotionSpeed, number> = {
  fast: 0.7,
  normal: 1,
  slow: 1.6,
  off: 0,
}

export const MOTION_STORAGE_KEY = 'trulek.motion'

export function readMotion(): MotionSpeed {
  try {
    const value = localStorage.getItem(MOTION_STORAGE_KEY)
    if (value && value in MOTION_FACTORS) return value as MotionSpeed
  } catch {
    /* storage unavailable — fall back to the default */
  }
  return 'normal'
}

export function applyMotion(speed: MotionSpeed): void {
  document.documentElement.style.setProperty('--motion', String(MOTION_FACTORS[speed]))
  document.documentElement.dataset.motion = speed
  try {
    localStorage.setItem(MOTION_STORAGE_KEY, speed)
  } catch {
    /* storage unavailable — the visual setting still applies */
  }
}

export function initMotion(): void {
  applyMotion(readMotion())
}

// Hidden tabs pause (rather than abandon) running animations so they resume in
// step instead of jumping. Returns a cleanup function for tests/shell teardown.
export function installMotionPause(): () => void {
  const sync = () => {
    if (document.hidden) document.documentElement.dataset.motionPaused = 'true'
    else document.documentElement.removeAttribute('data-motion-paused')
  }
  document.addEventListener('visibilitychange', sync)
  sync()
  return () => document.removeEventListener('visibilitychange', sync)
}
