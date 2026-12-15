import { describe, expect, it } from 'vitest'
import { parseDiffLines } from './diffLines'

const diff = [
  'diff --git a/notes.txt b/notes.txt',
  'index 1111111..2222222 100644',
  '--- a/notes.txt',
  '+++ b/notes.txt',
  '@@ -1,2 +1,2 @@',
  '-isi asli',
  '+isi baru',
  ' tetap ada',
].join('\n')

describe('diff line anchoring', () => {
  it('anchors each line to its target file and new-file line number', () => {
    const rows = parseDiffLines(diff)
    expect(rows).toHaveLength(8)
    expect(rows[0]).toMatchObject({ index: 0, path: null, line: null })
    expect(rows[4]).toMatchObject({ text: '@@ -1,2 +1,2 @@', line: null })
    expect(rows[5]).toMatchObject({ text: '-isi asli', path: 'notes.txt', line: null })
    expect(rows[6]).toMatchObject({ text: '+isi baru', path: 'notes.txt', line: 1 })
    expect(rows[7]).toMatchObject({ text: ' tetap ada', path: 'notes.txt', line: 2 })
  })

  it('tracks several files and never advances the counter on deletions', () => {
    const multi = [
      '--- a/a.txt',
      '+++ b/a.txt',
      '@@ -1,1 +1,2 @@',
      '-gone',
      '+one',
      '+two',
      '--- a/b.txt',
      '+++ b/b.txt',
      '@@ -5,1 +5,1 @@',
      '+five',
    ].join('\n')
    const rows = parseDiffLines(multi)
    expect(rows[4]).toMatchObject({ text: '+one', path: 'a.txt', line: 1 })
    expect(rows[5]).toMatchObject({ text: '+two', path: 'a.txt', line: 2 })
    expect(rows[9]).toMatchObject({ text: '+five', path: 'b.txt', line: 5 })
  })
})
