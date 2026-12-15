import { describe, expect, it } from 'vitest'
import { commentPrompt } from './attachments'
import type { DiffComment } from '../../lib/contracts'

const comment: DiffComment = {
  id: 'c1',
  diffLine: 3,
  path: 'notes.txt',
  line: 2,
  source: '+isi baru',
  text: 'buat lebih pendek',
}

describe('diff comments ride into the next turn prompt', () => {
  it('carries each comment with its file:line anchor and quoted source line', () => {
    const prompt = commentPrompt('tolong rapikan', [comment])
    expect(prompt.startsWith('tolong rapikan')).toBe(true)
    expect(prompt).toContain('Review comments on the diff')
    expect(prompt).toContain('- notes.txt:2 `+isi baru`: buat lebih pendek')
  })

  it('leaves the prompt untouched without comments', () => {
    expect(commentPrompt('halo', [])).toBe('halo')
  })
})
