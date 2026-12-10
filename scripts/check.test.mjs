import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import test from 'node:test'

const runner = path.resolve('scripts/check.mjs')
test('rejects unknown modes before launching any check', () => {
  const result = spawnSync(process.execPath, [runner, 'unknown'], { encoding: 'utf8' })
  assert.equal(result.status, 2)
  assert.match(result.stderr, /Usage:/)
})

function withNpmStub(exitCode, assertion) {
  const directory = mkdtempSync(path.join(tmpdir(), 'trulek check runner '))
  try {
    const log = path.join(directory, 'calls.jsonl')
    const stub = path.join(directory, 'fake npm.mjs')
    writeFileSync(
      stub,
      `import fs from 'node:fs';
fs.appendFileSync(${JSON.stringify(log)}, JSON.stringify(process.argv.slice(2)) + '\\n');
process.exit(${exitCode});\n`,
    )
    const result = spawnSync(process.execPath, [runner, 'frontend'], {
      encoding: 'utf8',
      env: { ...process.env, npm_execpath: stub },
    })
    const calls = readFileSync(log, 'utf8')
      .trim()
      .split('\n')
      .map((line) => JSON.parse(line))
    assertion(result, calls)
  } finally {
    rmSync(directory, { recursive: true, force: true })
  }
}

test('preserves failure exit codes and never launches subsequent checks', () => {
  withNpmStub(7, (result, calls) => {
    assert.equal(result.status, 7)
    assert.deepEqual(calls, [['run', 'format:check']])
  })
})

test('runs the complete frontend check sequence with no mutating formatter', () => {
  withNpmStub(0, (result, calls) => {
    assert.equal(result.status, 0)
    assert.deepEqual(calls, [
      ['run', 'format:check'],
      ['run', 'test:checks'],
      ['run', 'lint'],
      ['run', 'typecheck'],
      ['run', 'test', '--', '--run'],
      ['run', 'test:backend:sql'],
      ['run', 'build'],
    ])
  })
})
