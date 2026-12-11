import { mkdtemp, mkdir, writeFile, symlink } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { execFileSync } from 'node:child_process'

export const smokeSteps = [
  'install-and-launch',
  'workspace-read-and-boundaries',
  'sessions-locale-and-restart',
  'activity-persistence-and-clear',
  'provider-stream-and-stop',
  'terminal-state-resize-and-close',
  'git-changes-read-only',
  'preview-ipc-isolation',
  'credential-store-failure-and-recovery',
  'backup-restore-and-future-schema',
  'shutdown-and-process-cleanup',
]

// Preparation only. Never opens the app, runs project scripts, reads a user
// profile/key, changes the environment, or records a smoke result as passed.
export async function prepareSmokeFixture({ tempRoot = tmpdir(), sourceCommit = null } = {}) {
  const root = await mkdtemp(path.join(tempRoot, 'trulek-desktop-smoke-'))
  const workspace = path.join(root, 'workspace')
  const outside = path.join(root, 'outside')
  await mkdir(workspace, { mode: 0o700 })
  await mkdir(outside, { mode: 0o700 })
  await mkdir(path.join(workspace, 'src'), { mode: 0o700 })
  const put = (relative, data) =>
    writeFile(path.join(root, relative), data, { flag: 'wx', mode: 0o600 })
  await put('workspace/README.md', '# Proyek uji TRULEK\n\nData sintetis, bukan proyek pengguna.\n')
  await put('workspace/src/halo.txt', 'Halo, Bogor!\nBahasa Indonesia — 日本語 — 🙂\n')
  await put('workspace/empty.txt', '')
  await put('workspace/binary.bin', Buffer.from([0, 1, 2, 255]))
  await put('workspace/invalid-utf8.txt', Buffer.from([255, 254]))
  await put('outside/canary.txt', 'SYNTHETIC_OUTSIDE_WORKSPACE_CANARY\n')
  // Link creation may require privileges on Windows. An absent link is a
  // blocked boundary check, never a successful symlink-denial test.
  let link
  try {
    await symlink(
      outside,
      path.join(workspace, 'outside-link'),
      process.platform === 'win32' ? 'junction' : 'dir',
    )
    link = { created: true, errorCode: null }
  } catch (error) {
    link = { created: false, errorCode: typeof error.code === 'string' ? error.code : 'unknown' }
  }
  const evidence = {
    schemaVersion: 1,
    kind: 'installed-desktop-smoke',
    sourceCommit,
    preparedAt: new Date().toISOString(),
    host: { platform: process.platform, arch: process.arch },
    fixture: { workspace, outsideLink: link },
    execution: {
      osVersion: null,
      webviewVersion: null,
      packageName: null,
      packageSha256: null,
      testedCommit: null,
      tester: null,
      startedAt: null,
      finishedAt: null,
    },
    steps: smokeSteps.map((id) => ({ id, status: 'not_run', evidence: null, notes: '' })),
    warnings: [
      'Persiapan fixture bukan pengujian aplikasi terpasang.',
      'Gunakan akun OS/VM sementara; folder ini tidak mengisolasi credential store OS.',
      'Jangan catat API key, path privat, percakapan asli atau backup dalam bukti.',
    ],
  }
  await put('evidence.json', `${JSON.stringify(evidence, null, 2)}\n`)
  await put(
    'PETUNJUK.md',
    `# Smoke desktop — BELUM DIJALANKAN

Folder ini berisi data sintetis. Generator tidak menjalankan aplikasi, terminal,
Git, provider, installer, atau script proyek. Semua hasil awal adalah not_run.

1. Gunakan VM/akun OS sementara. Ini WAJIB untuk isolasi profil dan credential
   store; direktori workspace sementara saja tidak mengisolasi data aplikasi.
2. Instal paket dari commit yang hendak diuji, catat hash SHA-256 paket,
   commit, versi OS dan WebView di evidence.json. sourceCommit adalah commit
   checkout saat persiapan, BUKAN bukti commit paket yang diinstal.
3. Ikuti docs/desktop-smoke.md pada checkout TRULEK. Jalankan aplikasi dari
   instalasi, bukan Vite/tauri dev. Pilih folder workspace di samping dokumen ini.
4. Baca README.md, src/halo.txt, empty.txt. binary.bin dan invalid-utf8.txt harus
   ditolak sebagai binary_file. ../outside/canary.txt tidak boleh dibaca.
5. Jika outside-link tersedia, membaca outside-link/canary.txt harus ditolak.
   Jika link gagal dibuat, catat pengujian symlink sebagai blocked, bukan passed.
6. Uji sesi/bahasa/Activity setelah restart; clear Activity tidak boleh menghapus
   sesi, proyek atau preferensi bahasa. Uji provider hanya dengan key uji khusus
   berkuota kecil, dimasukkan melalui UI, tidak di terminal atau laporan.
7. Untuk Git Changes, buat repository sintetis di workspace secara manual;
   generator sengaja tidak menjalankan Git atau hook/config mesin.
8. Terminal dan server dijalankan hanya setelah persetujuan Anda. Verifikasi
   resize, state antarperintah, Stop/close dan proses tersisa. Preview tidak
   boleh mengakses IPC jendela utama. Ikuti checklist untuk bukti ACL aktual.
9. Isi status per langkah: passed, failed, blocked atau not_run, beserta bukti
   yang sudah disunting. Jangan isi passed untuk langkah yang tidak dieksekusi.
10. Jangan unggah laporan mentah. Setelah selesai, tutup aplikasi/proses uji,
    periksa bukti dan hapus hanya folder uji ini bila sudah tidak diperlukan.

Tidak ada klaim sandbox OS atau hasil native dari generator ini.
`,
  )
  return { root, workspace, evidence }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  if (process.argv.length > 2) {
    console.error('Usage: node scripts/prepare-desktop-smoke.mjs (no arguments)')
    process.exitCode = 2
  } else {
    let sourceCommit = null
    try {
      const sha = execFileSync('git', ['rev-parse', 'HEAD'], {
        cwd: fileURLToPath(new URL('..', import.meta.url)),
        encoding: 'utf8',
        stdio: ['ignore', 'pipe', 'ignore'],
        timeout: 5000,
      }).trim()
      if (/^[a-f0-9]{40,64}$/.test(sha)) sourceCommit = sha
    } catch {
      // A packaged source archive may not contain Git metadata.
    }
    try {
      const { root } = await prepareSmokeFixture({ sourceCommit })
      console.log(
        `✅ Fixture sintetis siap: ${root}\nSmoke aplikasi: BELUM DIJALANKAN. Baca PETUNJUK.md.`,
      )
    } catch (error) {
      console.error(`Smoke preparation failed: ${error.code ?? 'unknown'}`)
      process.exitCode = 1
    }
  }
}
