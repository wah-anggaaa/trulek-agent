import { describe, expect, it } from 'vitest'
import { messages } from './messages'
import { errorCode, validModel, validSessionTitle } from '../lib/contracts'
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
    expect(errorCode({ code: 'unsupported_metadata' })).toBe('unsupported_metadata')
  })
  it('matches backend model and session-title boundaries', () => {
    for (const value of ['id', 'org/model:version', 'A'.repeat(128)])
      expect(validModel(value)).toBe(true)
    for (const value of ['', 'https://host', ' model', 'a b', 'a'.repeat(129), 'é', '-id', 'a\n'])
      expect(validModel(value)).toBe(false)
    expect(validSessionTitle('🙂'.repeat(120))).toBe(true)
    for (const value of ['', '  ', 'a'.repeat(121), 'a\n', 'a\u0085'])
      expect(validSessionTitle(value)).toBe(false)
  })
})
