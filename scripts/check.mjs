import { spawnSync } from 'node:child_process'

const mode = process.argv[2] ?? 'all'
if (!['frontend', 'backend', 'all'].includes(mode)) {
  console.error('Usage: node scripts/check.mjs [frontend|backend|all]')
  process.exit(2)
}
function run(command, args) {
  console.log(`\n> ${command} ${args.join(' ')}`)
  const result = spawnSync(command, args, { stdio: 'inherit', shell: false })
  if (result.error) console.error(result.error.message)
  if (result.error || result.signal || result.status !== 0) process.exit(result.status || 1)
}
function npm(script, ...args) {
  if (!process.env.npm_execpath) {
    console.error('Run checks through npm run check, check:frontend, or check:backend.')
    process.exit(2)
  }
  run(process.execPath, [process.env.npm_execpath, 'run', script, ...args])
}
if (mode !== 'backend') {
  npm('format:check')
  npm('test:checks')
  npm('lint')
  npm('typecheck')
  npm('test', '--', '--run')
  npm('test:backend:sql')
  npm('build')
}
if (mode !== 'frontend') {
  const manifest = ['--manifest-path', 'src-tauri/Cargo.toml']
  run('cargo', ['fmt', ...manifest, '--', '--check'])
  run('cargo', ['test', ...manifest, '--no-default-features', '--locked'])
  run('cargo', [
    'clippy',
    ...manifest,
    '--no-default-features',
    '--all-targets',
    '--locked',
    '--',
    '-D',
    'warnings',
  ])
}
