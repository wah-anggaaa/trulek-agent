import fs from 'node:fs'
import path from 'node:path'
// Metadata review gate, not a legal/security certification. Fail closed on new expressions.
const reviewed = new Set([
  'MIT',
  'ISC',
  'BSD-2-Clause',
  'BSD-3-Clause',
  'Apache-2.0',
  'Apache-2.0 OR MIT',
  'OFL-1.1',
  'MPL-2.0',
  'CC-BY-4.0',
  'BlueOak-1.0.0',
])
const lock = JSON.parse(fs.readFileSync('package-lock.json', 'utf8'))
const packages = Object.entries(lock.packages)
  .filter(([name]) => name)
  .sort(([a], [b]) => a.localeCompare(b))
for (const [name, pkg] of packages) {
  if (!reviewed.has(pkg.license)) throw new Error(`Unreviewed license: ${name}: ${pkg.license}`)
}
const rows = packages.map(
  ([name, pkg]) =>
    `| ${name.replace('node_modules/', '')} | ${pkg.version} | ${pkg.license} | ${pkg.dev ? 'development' : 'runtime'} |`,
)
const inventory =
  '# npm dependency license inventory\n\nGenerated from package-lock.json by `npm run licenses -- --write`. Includes platform-optional packages; their presence does not add supported TRULEK targets. Metadata only; see THIRD_PARTY_NOTICES.md for scope and limitations.\n\n| Package | Version | License metadata | Scope |\n| --- | --- | --- | --- |\n' +
  rows.join('\n') +
  '\n'
const notices = [
  'TRULEK — JavaScript and font runtime notices\n\nNative dependency notices are not complete yet. Do not distribute a desktop release until the Rust lockfile and notices are reviewed.\n',
]
for (const [name, pkg] of packages.filter(([, pkg]) => !pkg.dev)) {
  const names = fs
    .readdirSync(name)
    .filter((file) => /^(licen[sc]e|copying|notice)([.\-_]|$)/i.test(file))
  if (!names.length) throw new Error(`Missing runtime license text: ${name}`)
  notices.push(
    `\n${'='.repeat(72)}\n${name.replace('node_modules/', '')} ${pkg.version} (${pkg.license})\n`,
  )
  for (const file of names)
    if (fs.statSync(path.join(name, file)).isFile())
      notices.push(fs.readFileSync(path.join(name, file), 'utf8'))
}
const outputs = new Map([
  ['docs/npm-licenses.md', inventory],
  ['public/third-party-notices.txt', notices.join('\n')],
])
for (const [name, content] of outputs) {
  if (process.argv.includes('--write')) fs.writeFileSync(name, content)
  else if (!fs.existsSync(name) || fs.readFileSync(name, 'utf8') !== content)
    throw new Error(`${name} is stale; run npm run licenses -- --write and review changes`)
}
console.log(
  `Reviewed metadata for ${packages.length} npm packages; runtime license texts verified. Rust/transitive native audit still required.`,
)
