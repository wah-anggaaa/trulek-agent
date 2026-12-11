# Audit pra-merge PR #7

## Lingkup dan keputusan

Audit terhadap seluruh diff branch `arena/63d96923-trulek-agent` dibanding `origin/main`:
frontend/backend, kontrak IPC/ACL, lifecycle read/review/preflight/staging, terminal,
Activity, pagination/history, worker admission, recovery, script dan workflow CI,
serta kesesuaian dokumentasi dengan fitur yang benar-benar diaktifkan.

**Layak diintegrasikan sebagai foundation/review-only**, dengan syarat seluruh enam job
CI pada HEAD final sukses dan mergeability tetap bersih. Ini bukan persetujuan rilis
coding agent lengkap. Audit kode dan tes bukan pembuktian keamanan formal atau smoke
aplikasi/provider nyata. Hasil CI final dicatat pada komentar audit PR sebelum merge.

## Temuan dan perbaikan

✅ **A1 — state Git Changes dapat tertinggal lintas proyek (sedang).** Diff/status lama
masih berada di DOM saat pilihan proyek menjadi null atau berganti ketika panel tidak
aktif. Dua regression test mereproduksi kegagalan sebelum perbaikan. State dan request
sekarang diisolasi per identitas proyek dengan keyed component; tiga tes lulus termasuk
respons terlambat setelah A → null → A. Tidak menambah request/replay otomatis.

Tidak ditemukan blocker lain pada lingkup kode yang ditinjau. Risiko yang belum
terverifikasi tetap dibatasi seperti di bawah, bukan dilabeli selesai.

## Hasil peninjauan per area

- ✅ Workspace/worker: root berasal dari picker/ID tersimpan, bukan path ambient renderer;
  snapshot capability tidak retarget ke proyek baru; permit empat worker dimiliki worker
  sampai selesai. I/O workspace/shell detection dipisahkan dari mutex Service.
- ✅ Read/approval: opt-in tugas, consent spesifik backend session/turn/request/root-generation,
  sekali pakai, satu file 16 KiB, path terlindungi dan batas waktu; tidak memberi izin command.
  Konten file diperlakukan sebagai data tidak tepercaya. Ini JSON planner, bukan native tools.
- ✅ Review/preflight: snapshot penuh divalidasi, proposal hanya dipublikasikan setelah turn
  completed, TTL/cache bounded, survive ack tanpa rekonstruksi history. Accept bukan Apply.
  Preflight membaca saja; residensi/TTL diperiksa sesudah I/O, aktivasi root diperiksa lagi
  sebelum respons. Tidak ada CAS atau write permit dari hasil preflight.
- ✅ Staging: kandidat create_new/no-follow, bounded, sync dan cleanup best-effort; tidak ada
  commit/rename/IPC atau pemanggil runtime. Tidak mengganti file asli. Belum cocok untuk
  hostile concurrent directory mutator, crash recovery atau atomic target replacement.
- ✅ ACL/preview: command baru berada dalam permission narrow main-only; tidak ada remote
  origins/generic FS/shell grant baru. Preview eksternal berlabel lain tidak mendapat main
  capability; static HTML sandbox tanpa script/network sesuai CSP. Native isolation belum
  diverifikasi lewat installed smoke.
- ✅ Terminal: partial/error write melatch kegagalan input backend; frontend tidak replay input
  setelah uncertainty/overflow/disconnect. Terminal tetap proses host, bukan sandbox AI.
- ✅ Activity/recovery: metadata operasi tetap allowlisted/bounded tanpa argumen/key/konten;
  logging best-effort tidak mengubah operasi sukses menjadi gagal. Clear tidak menghapus
  history sesi/preferensi lain. Recovery SQL/offline bukan pengganti smoke profil asli.
- ✅ Frontend: kontrak listing diperbarui bersama backend/fixture; request stale, history window,
  pagination dan opt-in ditinjau. A1 diperbaiki. Demo Apply tidak menjadi izin produksi.
- ✅ CI/script: exit code pemeriksaan dipertahankan, lockfile tidak diubah, cache tidak
  melewatkan tes, failure annotations bounded dan hanya untuk keluaran sintetis/build.
  Tidak ada dependency atau permission baru pada perbaikan audit ini.

## Bukti validasi lokal perbaikan audit

✅ `npm run check:frontend`: 127 Vitest, 35 Python/SQL/ACL/recovery, enam test runner Node,
format, lint tanpa warning, typecheck dan production build. ✅ Browser E2E 46/46 dengan
Chromium sandbox. ✅ `npm audit --audit-level=high`: nol vulnerabilities saat pemeriksaan.
✅ `git diff --check`. Cargo tidak tersedia lokal; Rust tests/fmt/Clippy dan bundling
Windows/Linux wajib melalui enam job CI pada HEAD final, bukan klaim compile lokal.

## Batas terbuka yang tidak boleh dianggap fitur selesai

Safe Apply (izin terpisah, commit concurrency, metadata, hasil tidak pasti/recovery),
Check/command produksi, lifecycle dev server, native provider tool protocol, serta smoke
provider nyata/aplikasi terpasang Windows dan Linux tetap belum selesai. Staging tidak
terhubung ke produksi; crash dapat menyisakan kandidat dan cleanup bukan secure erase.
File yang disetujui dapat berisi rahasia; review/asli dapat masuk history lokal sesuai
disclosure. Tidak ada klaim atomic replacement atau seluruh end-to-end lulus.
