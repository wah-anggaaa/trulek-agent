// Diff line anchoring for inline review comments. A unified diff is parsed
// just far enough to give every displayed line a stable anchor: its position
// in the diff plus, when the hunk headers allow, the target file and the
// new-file line number.

export type DiffLine = {
  index: number
  text: string
  path: string | null
  line: number | null
}

export function parseDiffLines(diff: string): DiffLine[] {
  const rows: DiffLine[] = []
  let path: string | null = null
  let next = 0
  diff.split('\n').forEach((text, index) => {
    if (text.startsWith('+++ ')) {
      const target = text.slice(4).trim().replace(/^b\//, '')
      path = target === '/dev/null' ? null : target
      next = 0
    } else if (text.startsWith('@@')) {
      const match = /^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(text)
      next = match ? Number(match[1]) : 0
    }
    let line: number | null = null
    if (path && (text.startsWith('+') || text.startsWith(' ')) && next > 0) {
      line = next
      next += 1
    }
    rows.push({ index, text, path, line })
  })
  return rows
}
