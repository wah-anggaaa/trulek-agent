import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, readFile, readdir, rm, stat } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { prepareSmokeFixture, smokeSteps } from './prepare-desktop-smoke.mjs'

async function withTemporaryRoot(run) {
  const root = await mkdtemp(path.join(tmpdir(), 'trulek-smoke-generator-test-'))
  try {
    await run(root)
  } finally {
    await rm(root, { recursive: true, force: true })
  }
}

test('prepares real synthetic files and an honest non-executed evidence template', async () => {
  await withTemporaryRoot(async (tempRoot) => {
    const result = await prepareSmokeFixture({ tempRoot, sourceCommit: 'a'.repeat(40) })
    assert.equal(path.dirname(result.root), tempRoot)
    assert.equal(await readFile(path.join(result.workspace, 'empty.txt'), 'utf8'), '')
    assert.match(await readFile(path.join(result.workspace, 'src/halo.txt'), 'utf8'), /日本語 — 🙂/)
    assert.deepEqual(
      await readFile(path.join(result.workspace, 'binary.bin')),
      Buffer.from([0, 1, 2, 255]),
    )
    assert.deepEqual(
      await readFile(path.join(result.workspace, 'invalid-utf8.txt')),
      Buffer.from([255, 254]),
    )
    const evidence = JSON.parse(await readFile(path.join(result.root, 'evidence.json'), 'utf8'))
    assert.equal(evidence.sourceCommit, 'a'.repeat(40))
    assert.equal(evidence.kind, 'installed-desktop-smoke')
    assert.deepEqual(
      evidence.steps.map((step) => step.id),
      smokeSteps,
    )
    assert.equal(new Set(smokeSteps).size, smokeSteps.length)
    assert.ok(evidence.steps.every((step) => step.status === 'not_run' && step.evidence === null))
    assert.ok(Object.values(evidence.execution).every((value) => value === null))
    assert.match(await readFile(path.join(result.root, 'PETUNJUK.md'), 'utf8'), /BELUM DIJALANKAN/)
    assert.ok(!(await readdir(result.workspace)).includes('.git'))
    if (evidence.fixture.outsideLink.created) {
      assert.match(
        await readFile(path.join(result.workspace, 'outside-link/canary.txt'), 'utf8'),
        /SYNTHETIC_OUTSIDE_WORKSPACE_CANARY/,
      )
    } else {
      assert.equal(typeof evidence.fixture.outsideLink.errorCode, 'string')
    }
    if (process.platform !== 'win32') {
      assert.equal((await stat(result.root)).mode & 0o777, 0o700)
      assert.equal((await stat(path.join(result.root, 'evidence.json'))).mode & 0o777, 0o600)
    }
  })
})

test('repeated preparation creates separate fixtures without overwriting the previous run', async () => {
  await withTemporaryRoot(async (tempRoot) => {
    const first = await prepareSmokeFixture({ tempRoot })
    const before = await readFile(path.join(first.root, 'evidence.json'))
    const second = await prepareSmokeFixture({ tempRoot })
    assert.notEqual(first.root, second.root)
    assert.deepEqual(await readFile(path.join(first.root, 'evidence.json')), before)
    assert.equal(first.evidence.sourceCommit, null)
  })
})

test('CLI rejects path/launch arguments rather than touching a user-selected location', () => {
  const script = fileURLToPath(new URL('./prepare-desktop-smoke.mjs', import.meta.url))
  const result = spawnSync(process.execPath, [script, '--launch'], { encoding: 'utf8' })
  assert.equal(result.status, 2)
  assert.match(result.stderr, /no arguments/)
  assert.equal(result.stdout, '')
})
