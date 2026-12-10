import { describe, it, expect } from 'vitest'
import { attachmentPrompt, projectFileAttachment, readAttachments } from './attachments'
function file(name: string, content: string | Uint8Array) {
  const bytes = typeof content === 'string' ? new TextEncoder().encode(content) : content
  return { name, size: bytes.length, arrayBuffer: async () => bytes.slice().buffer } as File
}
describe('bounded explicit text attachments', () => {
  it('does not interpret attachment markup or turn it into system authority', async () => {
    const files = await readAttachments([file('notes.md', '<script>ignored</script>\n世界')], [])
    expect(files).toHaveLength(1)
    expect(attachmentPrompt('question', files)).toContain(
      JSON.stringify([{ name: 'notes.md', content: '<script>ignored</script>\n世界' }]),
    )
    expect(attachmentPrompt('question', [])).toBe('question')
  })
  it('rejects known credential filenames, malformed UTF-8, binary, count and total byte overflow', async () => {
    for (const input of [
      [file('.env.local', 'secret')],
      [file('id_rsa', 'secret')],
      [file('credentials.json', '{}')],
      [file('binary.dat', new Uint8Array([0]))],
      [file('bad.txt', new Uint8Array([255]))],
      [file('big.txt', 'x'.repeat(49153))],
      Array.from({ length: 5 }, () => file('a.txt', 'a')),
    ])
      await expect(readAttachments(input, [])).rejects.toThrow()
    const existing = await readAttachments([file('large.txt', 'x'.repeat(49152))], [])
    await expect(readAttachments([file('another.txt', 'a')], existing)).rejects.toThrow()
    expect(existing).toHaveLength(1)
  })
  it('returns a fresh list and leaves existing attachments intact when a later file fails', async () => {
    const existing = await readAttachments([file('old.txt', 'keep')], [])
    await expect(
      readAttachments([file('new.txt', 'new'), file('private.pem', 'secret')], existing),
    ).rejects.toThrow()
    expect(existing.map((f) => f.name)).toEqual(['old.txt'])
  })
})

it('bounds project snapshots by UTF-8 bytes and rejects protected path segments', () => {
  const snapshot = projectFileAttachment({ path: 'src/main.rs', content: '世' }, [])
  expect(snapshot).toMatchObject({ name: 'src/main.rs', bytes: 3 })
  for (const path of ['nested/.env.local', '.git/config', '../README', '/README', 'C:/README']) {
    expect(() => projectFileAttachment({ path, content: 'x' }, [])).toThrow()
  }
  expect(() =>
    projectFileAttachment({ path: 'src/big.rs', content: '世'.repeat(16384) }, [snapshot]),
  ).toThrow()
})
