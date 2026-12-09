import { describe, expect, it } from 'vitest'
import { messages } from './messages'
import { errorCode } from '../lib/contracts'
describe('localization and error boundary', () => {
  it('has exact locale key parity and no empty translations', () => {
    expect(Object.keys(messages.id).sort()).toEqual(Object.keys(messages.en).sort())
    for (const locale of Object.values(messages))
      for (const text of Object.values(locale)) expect(text.trim()).not.toBe('')
  })
  it('does not trust unknown native payloads', () => {
    expect(errorCode({ code: '<script>' })).toBe('io')
    expect(errorCode('secret')).toBe('io')
    expect(errorCode(null)).toBe('io')
    expect(errorCode({ code: 'outside_workspace' })).toBe('outside_workspace')
  })
})
