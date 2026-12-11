# Rencana peningkatan repositori TRULEK

Tanggal: 10 Desember 2026

Status: implementasi bertahap telah dimulai atas persetujuan pengguna. Lihat status aktual di bawah; tanda ✅ berlaku hanya untuk lingkup yang disebutkan, bukan klaim lulus desktop/native.

## Backlog coding agent produksi

✅ Permintaan pencatatan fitur yang belum terhubung/berfungsi penuh ditindaklanjuti di [rencana coding agent produksi](rencana-coding-agent-produksi.md). Dokumen tersebut memisahkan verifikasi koneksi native, read/approval AI, review/apply, check/command, lifecycle dev server/preview dan gerbang end-to-end. Tahap 1 kini dimulai dengan generator fixture dan laporan smoke sintetis (`npm run smoke:prepare`); belum merupakan hasil uji aplikasi terpasang.

## Tujuan dan batasan

Memprioritaskan keandalan riwayat percakapan, keamanan input terminal, dan integrasi desktop; kemudian memperbaiki skalabilitas workspace, dokumentasi, dan pengalaman pengembang.

- Implementasi telah disetujui pengguna. Tidak ada commit, push, atau PR pada batch ini.
- Pertahankan batas keamanan workspace, ACL IPC main-window, dan pemisahan preview tidak tepercaya.
- Jangan otomatis mengulang input terminal atau permintaan provider yang hasil penerimaannya tidak pasti.
- Jangan menghapus data pengguna atau mengubah skema database tanpa kebutuhan dan strategi migrasi yang ditinjau.
- Setiap perubahan harus disertai regression test. Pengujian fixture/browser bukan pengganti pengujian aplikasi desktop terpasang.

## Urutan prioritas

Urutan berikut mengikuti nilai dampak dan risiko dari tinjauan. Pekerjaan nomor 3 dimulai lebih awal karena infrastruktur pengujian desktop menjadi gerbang verifikasi untuk perubahan lain.

### 1. Riwayat percakapan tetap dapat menjangkau turn terbaru

**Kategori:** bug · **Prioritas:** tinggi

**File terkait:**

- `src/features/workspace/useSessions.ts`
- `src/features/workspace/useSessions.test.ts`
- `src/features/workspace/SessionViews.tsx`

**Masalah:** `boundedHistory()` mempertahankan bagian awal dari daftar yang diurutkan menaik. Setelah batas 200 turn atau 2 MiB tercapai, turn terbaru dapat dibuang dari tampilan. Cursor pemuatan juga perlu konsisten dengan data yang benar-benar dapat diakses.

**Langkah:**

1. Tambahkan test yang mereproduksi hilangnya turn terbaru pada batas jumlah dan byte.
2. Tentukan model navigasi riwayat: jendela terbatas yang memprioritaskan turn terbaru, dengan navigasi eksplisit untuk bagian lama.
3. Pisahkan cursor backend, rentang yang ditampilkan, dan status batas tampilan; jangan menganggap data yang terpotong sudah tersedia bagi pengguna.
4. Pastikan `acceptTurn()` memperbarui turn lama tanpa duplikasi dan tetap menampilkan hasil terbaru.
5. Perbarui pesan UI ID/EN jika perilaku navigasi berubah.

**Kriteria selesai:**

- Turn baru tetap dapat dilihat dalam percakapan 201+ turn dan ketika batas 2 MiB tercapai.
- Riwayat lama dapat dijangkau tanpa menambah penggunaan memori tanpa batas.
- Pemindahan sesi saat request berjalan tidak mencampur data.
- Test mencakup pemotongan di tengah halaman, turn selesai saat pemuatan berjalan, dan deduplikasi.

### 2. Input terminal tidak kehilangan potongan tanpa status yang jelas

**Kategori:** kode berisiko · **Prioritas:** tinggi

**File terkait:**

- `src/features/workspace/TerminalWorkspace.tsx`
- `src/features/workspace/TerminalWorkspace.test.tsx`
- `src-tauri/src/terminal.rs`
- `src-tauri/src/terminal/unix.rs`
- `src-tauri/src/terminal/windows.rs`

**Masalah:** overflow antrean frontend membuang event input, sementara antrean sebelumnya dapat tetap berjalan. Partial write backend dapat berarti sebagian byte sudah diterima meskipun operasi melaporkan kegagalan.

**Langkah:**

1. Buat test overflow, partial write, dan kegagalan pada chunk kedua.
2. Definisikan state input yang jelas: siap, mengantre, dan terhenti karena hasil pengiriman tidak pasti.
3. Terapkan backpressure berbatas atau hentikan input secara eksplisit saat kapasitas tidak cukup.
4. Tampilkan peringatan bahwa sebagian input mungkin sudah diterima; jangan menawarkan replay otomatis.
5. Pastikan error mencegah pengiriman chunk berikutnya yang belum dimulai.

**Kriteria selesai:**

- Paste besar dan bracketed paste tidak kehilangan potongan tanpa peringatan yang jelas.
- Setelah error yang tidak pasti, tidak ada pengiriman chunk lanjutan secara otomatis.
- Tidak ada retry/replay keystroke otomatis.
- Antrean tetap berbatas dan operasi close tetap tersedia.

### 3. Smoke test aplikasi desktop terpasang di Windows dan Linux

**Kategori:** kekurangan pengujian · **Prioritas:** tinggi

**File terkait:**

- `.github/workflows/ci.yml`
- `playwright.config.ts`
- `tests/e2e/workspace.spec.ts`
- `src-tauri/src/desktop.rs`
- `src-tauri/capabilities/`
- `docs/acceptance.md`

**Masalah:** E2E browser berbasis fixture tidak menguji keseluruhan React → IPC → backend pada WebView asli. Keberhasilan build dan packaging tidak membuktikan aplikasi terpasang berfungsi.

**Langkah:**

1. Buat checklist smoke yang dapat dijalankan manual terlebih dahulu menggunakan data dan direktori sementara.
2. Pilih sarana otomasi yang benar-benar mendukung WebView Windows/Linux; jangan menyamakan browser fixture dengan native E2E.
3. Verifikasi instalasi/startup, pemilihan workspace, persistensi setelah restart, terminal start/input/resize/close, dan penutupan aplikasi.
4. Uji bahwa preview proyek tidak memiliki akses ke command IPC utama.
5. Uji credential store terkunci/tidak tersedia tanpa kredensial produksi.
6. Publikasikan hasil per OS dengan commit, paket, langkah, dan batas cakupan; simpan artefak kegagalan tanpa rahasia.

**Kriteria selesai:**

- Ada hasil smoke aplikasi terpasang untuk Windows dan Linux.
- Hasil membedakan test otomatis, manual, fixture, native, dan yang belum dijalankan.
- Smoke menjadi gerbang sebelum rilis. Sampai otomasi stabil, checklist manual tidak boleh dilaporkan sebagai keberhasilan otomatis.

### 4. Pemulihan polling output terminal

**Kategori:** bug ketahanan · **Prioritas:** menengah–tinggi

**File terkait:**

- `src/features/workspace/TerminalWorkspace.tsx`
- `src/features/workspace/TerminalWorkspace.test.tsx`

**Masalah:** satu error polling menghentikan penjadwalan berikutnya, sementara input dapat tetap aktif.

**Langkah:**

1. Tambahkan test satu poll gagal lalu layanan pulih.
2. Bedakan error sementara, handle tidak ditemukan, dan proses selesai.
3. Sediakan retry baca terbatas dengan backoff atau tombol sambungkan ulang, menggunakan cursor terakhir.
4. Tampilkan status output terputus dan cegah pengguna mengetik tanpa mengetahui status koneksi.
5. Batalkan timer dan abaikan respons usang ketika tab/terminal berganti atau komponen dilepas.

**Kriteria selesai:**

- Pemulihan tidak menduplikasi output atau mengulang input.
- Terminal yang hilang tidak memicu retry tanpa batas.
- Cursor dan pesan truncation tetap benar setelah reconnect.

### 5. Pagination sesi melampaui 250 baris

**Kategori:** bug · **Prioritas:** menengah

**File terkait:**

- `src/features/workspace/useSessions.ts`
- `src/features/workspace/useSessions.test.ts`
- `src/features/workspace/SessionViews.tsx`

**Masalah:** `.slice(0, 250)` membuang sesi tambahan, tetapi offset terus maju dan status pemuatan masih dapat menyatakan ada halaman berikutnya.

**Langkah:**

1. Reproduksi kasus 251 dan 301 sesi.
2. Gunakan halaman/jendela daftar berbatas yang memungkinkan navigasi ke semua sesi; evaluasi keyset pagination bila perubahan backend diperlukan.
3. Selaraskan cursor/offset dengan rentang halaman yang benar-benar ditampilkan.
4. Tangani pembuatan sesi baru ketika daftar penuh tanpa melewatkan atau menggandakan sesi.

**Kriteria selesai:**

- Tidak ada tombol pemuatan yang terus mengambil data lalu membuang seluruh hasilnya.
- Sesi lama tetap dapat dijangkau dengan penggunaan memori berbatas.
- Pergantian proyek dan penambahan sesi tidak menghasilkan data lintas scope atau duplikasi.

### 6. Aktivasi workspace tidak bergantung pada listing lengkap

**Kategori:** bug kegunaan · **Prioritas:** menengah

**File terkait:**

- `src-tauri/src/workspace.rs`
- `src-tauri/src/desktop.rs`
- `src-tauri/tests/workspace.rs`
- `src/lib/contracts.ts` dan `src/lib/ipc.ts` jika kontrak listing berubah

**Masalah:** aktivasi memanggil listing root, yang gagal seluruhnya jika entri lebih dari 2.000 atau satu nama tidak dapat direpresentasikan sebagai UTF-8.

**Langkah:**

1. Pisahkan pemeriksaan kemampuan membuka direktori dari enumerasi seluruh isinya.
2. Tentukan kontrak listing berbatas dengan pagination atau penanda truncation yang terlihat.
3. Tentukan kebijakan nama yang tidak didukung: laporkan/lewati secara eksplisit tanpa membuat path pengganti yang ambigu.
4. Pertahankan validasi path dan larangan symlink/reparse point yang ada.

**Kriteria selesai:**

- Proyek dengan 2.001 entri dapat diaktifkan.
- Nama non-UTF-8 di Unix tidak menggagalkan seluruh pembukaan proyek.
- Perubahan direktori selama listing ditangani tanpa panic atau pelanggaran batas workspace.

### 7. Kurangi I/O di bawah mutex layanan global

**Kategori:** risiko responsivitas · **Prioritas:** menengah

**File terkait:**

- `src-tauri/src/desktop.rs`
- `src-tauri/src/workspace.rs`
- `src-tauri/src/storage.rs`

**Masalah:** helper `task()` menahan mutex `Service` selama closure melakukan I/O filesystem. Memindahkan pekerjaan ke `spawn_blocking` tidak menghilangkan antrean pada mutex bersama.

**Langkah:**

1. Petakan operasi dan urutan lock sebelum refactor.
2. Pisahkan akses storage dari handle capability workspace; ambil handle yang aman di bawah lock, lalu lakukan I/O di luar lock.
3. Tentukan semantik pergantian proyek saat operasi berjalan agar otorisasi tidak memakai state usang secara keliru.
4. Batasi konkurensi dan jumlah pekerjaan tertunda.
5. Bedakan timeout menunggu hasil dari pembatalan I/O sebenarnya; jangan membiarkan worker tertahan bertambah tanpa batas.

**Kriteria selesai:**

- Test dengan I/O yang sengaja ditahan membuktikan operasi independen tetap dapat selesai.
- Tidak ada deadlock atau urutan lock terbalik.
- Test batas workspace dan pergantian proyek tetap lulus.

### 8. Panduan backup, pemulihan, dan penghapusan data

**Kategori:** dokumentasi · **Prioritas:** menengah

**File terkait:**

- `README.md`
- `docs/backend.md`
- Dokumen panduan data baru di `docs/` bila diperlukan
- `src-tauri/src/storage.rs` sebagai rujukan perilaku

**Langkah:**

1. Dokumentasikan lokasi data aktual Windows/Linux dan sifat plaintext riwayat.
2. Jelaskan backup dengan aplikasi tertutup atau mekanisme backup SQLite yang konsisten; jangan menganjurkan penyalinan database aktif secara sembarang.
3. Jelaskan pemulihan, kompatibilitas versi skema, dan tindakan aman ketika startup gagal.
4. Bedakan penghapusan database/riwayat dari penghapusan kredensial di penyimpanan OS.
5. Uji panduan menggunakan profil sementara, bukan data pengguna asli.

**Kriteria selesai:** pengguna dapat mengikuti prosedur backup/restore dan penghapusan tanpa menebak lokasi, menghapus workspace, atau menganggap penghapusan database juga mencabut kredensial OS.

### 9. Perintah validasi lokal dan dokumentasi kondisi terkini

**Kategori:** developer experience · **Prioritas:** menengah–rendah

**File terkait:**

- `package.json`
- `.github/workflows/ci.yml`
- `README.md`
- `docs/backend.md`

**Langkah:**

1. Tambahkan perintah non-mutating seperti `check:frontend` dan `check:backend`, ditambah agregator bila sesuai lintas platform.
2. Selaraskan perintah dengan pemeriksaan wajib CI: format-check, lint, typecheck, unit test, SQL, build, serta Rust fmt/test/Clippy dengan lockfile tetap.
3. Dokumentasikan prasyarat Node, Rust, Python, library desktop, dan instalasi browser test.
4. Pisahkan panduan kondisi terkini dari arsip checkpoint historis; tautkan arsip tanpa menjadikannya petunjuk utama.
5. Pastikan perintah berhenti dengan exit code gagal dan tidak menjalankan auto-format, pembaruan lockfile, atau penghapusan data.

**Kriteria selesai:** kontributor dari checkout bersih dapat menjalankan pemeriksaan yang relevan dengan instruksi singkat dan mengetahui test mana yang memerlukan OS/desktop tertentu.

## Pembagian tahap pelaksanaan

| Tahap                      | Lingkup                                                               | Gerbang penyelesaian                                               |
| -------------------------- | --------------------------------------------------------------------- | ------------------------------------------------------------------ |
| A — Reproduksi dan kontrak | Regression test nomor 1–2; checklist dan pilihan sarana smoke nomor 3 | Perilaku gagal terdokumentasi, desain batas data/input disepakati  |
| B — Keandalan kritis       | Perbaikan nomor 1–2; mulai smoke native                               | Test regresi lulus, tidak ada replay input, hasil terbaru terlihat |
| C — Navigasi dan pemulihan | Nomor 4–6                                                             | Pagination, reconnect, dan workspace besar lulus test batas        |
| D — Responsivitas          | Nomor 7                                                               | Test konkurensi dan batas otorisasi lulus                          |
| E — Operasional dan DX     | Nomor 8–9; finalisasi smoke nomor 3                                   | Panduan teruji, validasi lokal jelas, bukti smoke per OS tersedia  |

Perubahan sebaiknya dibagi menjadi unit kecil berdasarkan perilaku, bukan satu refactor besar. Nomor 8–9 dapat dikerjakan paralel selama isi panduannya mengikuti implementasi aktual.

## Strategi validasi

Untuk implementasi berikutnya, jalankan pemeriksaan sesuai area yang berubah dan gunakan CI lintas OS sebelum menyatakan selesai:

- Frontend: format-check, lint, typecheck, Vitest mode run, build, dan E2E browser yang relevan.
- SQL: `python3 -B -m unittest discover -s tests/backend -v`.
- Rust: fmt check, test headless, Clippy, test native, serta build terkunci sesuai workflow CI.
- Integrasi: smoke aplikasi terpasang di Windows/Linux, termasuk isolasi preview dan lifecycle terminal.
- Dokumentasi: verifikasi instruksi terhadap checkout/profil sementara.

**Baseline tinjauan:** 23 test SQL lulus. Suite Rust/frontend dan aplikasi desktop tidak dijalankan dalam tinjauan awal; Cargo tidak tersedia di lingkungan tersebut. Klaim historis CI dalam dokumentasi tidak dianggap sebagai hasil pengujian baru untuk rencana ini.

## Status pekerjaan — 10 Desember 2026

| Nomor | Status                       | Hasil dan batas verifikasi                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| ----- | ---------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1     | ✅ Selesai, lingkup frontend | Riwayat berbatas mempertahankan suffix terbaru; turn live tidak lagi dibuang karena mempertahankan prefix lama. Pemuatan lanjutan tetap tersedia; refresh mengembalikan halaman awal. Test mencakup batas jumlah, byte, cursor, dan respons usang.                                                                                                                                                                                                                                |
| 2     | Sebagian                     | ✅ Renderer menghentikan input saat overflow/error, membatalkan chunk yang belum dikirim, menampilkan peringatan hasil tidak pasti, dan mempertahankan blokir saat tab dibuka kembali. Test mencakup bracketed paste dan error chunk kedua. ✅ Implementasi backend kini melatch error/partial write sepanjang umur terminal. Test fault-injection short write, WouldBlock, Interrupted, BrokenPipe dan oversize sudah ditambahkan; belum dieksekusi karena Cargo tidak tersedia. |
| 3     | Sebagian                     | ✅ Checklist gerbang dan format bukti tersedia di `desktop-smoke.md`. Pemilihan/implementasi native E2E runner dan eksekusi aplikasi terpasang Windows/Linux belum selesai.                                                                                                                                                                                                                                                                                                       |
| 4     | ✅ Selesai, lingkup frontend | Poll baca retry maksimal tiga kali dengan exponential backoff pada cursor terakhir. Input dinonaktifkan saat output terputus, handle hilang tidak di-retry, timer dibersihkan saat effect berakhir. Buka kembali tab untuk percobaan koneksi baru; input yang tidak pasti tetap diblokir.                                                                                                                                                                                         |
| 5     | ✅ Selesai, lingkup frontend | Jendela 250 sesi bergeser ke halaman lanjutan, bukan membuang semua hasil setelah batas. Test 301 sesi dan refresh ke awal lulus.                                                                                                                                                                                                                                                                                                                                                 |
| 6     | Sebagian                     | ✅ Implementasi sumber: probe aktivasi terpisah; kontrak listing berbatas dengan truncated/skippedEntries; UI/IPC/fixture/E2E diperbarui. Test Rust batas 2.000/2.001+ dan nama non-UTF-8 ditambahkan, belum dieksekusi. Test peringatan UI/IPC lulus. Tidak ada pagination penuh; batas terlihat eksplisit.                                                                                                                                                                      |
| 7     | Sebagian                     | ✅ Implementasi sumber: snapshot capability Arc; read/list/reviewed-file/aktivasi/deteksi shell di luar mutex Service; spawn terminal melepas Service sebelum registry; Git dan filesystem dibatasi empat worker. Test snapshot lama saat proyek berpindah, budget dan pelepasan permit ditambahkan. Verifikasi Rust/native masih tertunda.                                                                                                                                       |
| 8     | Sebagian                     | ✅ Panduan backup/restore/penghapusan dan batas kredensial OS tersedia di `data-recovery.md`, ditautkan README. ✅ Tiga test rehearsal SQLite offline kini lulus di sandbox; uji prosedur pada profil OS/aplikasi terpasang masih tertunda.                                                                                                                                                                                                                                       |
| 9     | Sebagian                     | ✅ `check`, `check:frontend`, `check:backend` tersedia, gagal cepat, tanpa shell/auto-format/reset. Panduan prasyarat dan pemisahan instruksi operasional dari arsip ditambahkan. Jalur frontend lulus; verifikasi backend dan eksekusi script di Windows masih tertunda.                                                                                                                                                                                                         |

### Validasi batch implementasi

- ✅ `npm run check:frontend`: format-check, lint, typecheck, Vitest, SQL test, production build.
- ✅ Test tambahan terminal: overflow, blokir setelah tab remount, kegagalan chunk kedua/bracketed paste, pemulihan poll pada cursor terakhir, dan handle tidak ditemukan.
- ✅ Runner menolak mode tidak dikenal dengan exit code 2; Cargo hilang menghasilkan exit code gagal, bukan dilewati diam-diam.
- ⏳ `npm run check:backend` terblokir: `spawnSync cargo ENOENT` (Cargo tidak tersedia).
- ✅ Batch lanjutan: 82 test Vitest dan 23 test SQL lulus; tiga test runner Node juga lulus. `check:frontend` mencakup test runner, format-check, lint, typecheck, unit, SQL dan build.
- ✅ Browser E2E: 43 test lulus dengan Chromium 158 di sandbox, termasuk ID/EN, aksesibilitas dan stub IPC homepage yang sudah memakai kontrak listing baru. Ini bukan WebView/IPC native.
- Percobaan E2E pertama gagal saat peluncuran browser karena `libnspr4.so` tidak tersedia. Setelah library Chromium disediakan dari cache tooling lokal, seluruh suite lulus; tidak ada assertion yang dilewati/dilonggarkan.
- ✅ Sumber Rust yang berubah berhasil diparse/diformat memakai `@scalar/rust-fmt` 0.5.0 (WASM berbasis rustfmt 1.99.1), dipasang hanya di `.cache/`. Ini **bukan** compile/typecheck, test Rust, Clippy, atau bukti kecocokan `cargo fmt` toolchain 1.100.1.
- ⏳ Aplikasi terpasang Windows/Linux, PTY/ConPTY baru dan smoke backup/restore OS tetap belum dijalankan. Binary browser dan formatter hanya tooling cache terabaikan, bukan dependency produksi baru.

### Batch penguatan regresi — selesai di lingkungan lokal ✅

- ✅ Nomor 5: bug cursor setelah create pada daftar penuh direproduksi oleh test gagal, kemudian diperbaiki. Tail yang tergeser tetap ditawarkan lewat pemuatan berikutnya, termasuk bila sebelumnya `hasMore=false`.
- ✅ Nomor 1: peringatan jendela riwayat terpotong tidak hilang setelah halaman akhir kosong; hanya refresh eksplisit yang mereset konteks jendela.
- ✅ Nomor 2: paste yang belum selesai saat tab/bahasa berubah ditandai tidak pasti. Respons IPC lama yang akhirnya sukses tidak mengaktifkan kembali input. Test mereproduksi kegagalan sebelum perbaikan dan lulus sesudahnya.
- ✅ Nomor 4: input menunggu poll output pertama yang sukses; test memastikan tepat tiga retry setelah error awal, tidak ada retry tanpa batas, dan timer pending dibatalkan saat unmount tanpa replay/close shell otomatis.
- ✅ Nomor 8, lingkup offline: tiga test backup/restore SQLite produksi dengan data sementara lulus, mencakup Unicode/output parsial, WAL setelah close, menjaga salinan sebelum restore/workspace, serta future-schema tanpa perubahan byte. **Smoke aplikasi terpasang/credential store tetap tertunda.**
- ✅ Nomor 9, konfigurasi: job CI `portable-windows` ditambahkan untuk test runner Node dan SQL/recovery tanpa Cargo/npm install. **Job belum dieksekusi di Windows pada batch ini**, bukan hasil lulus Windows.
- ✅ Validasi lokal terbaru: **88 test Vitest, 26 test SQL/recovery, 3 test runner Node**, format-check, lint tanpa warning, typecheck dan production build lulus lewat `check:frontend`.
- ✅ Seluruh **43 test browser E2E** dijalankan ulang dan lulus setelah perubahan ini (Chromium sandbox, tetap bukan desktop native).

### Koneksi Activity ke backend — implementasi selesai ✅

- ✅ Proxy logging React dihapus. Activity mengambil/menghapus data melalui IPC, bukan memproduksi log native dari frontend.
- ✅ Implementasi sumber backend menyimpan maksimal 100 metadata operasi tetap ke SQLite, dengan readback tervalidasi dan clear spesifik. Pencatatan best-effort tidak mengubah hasil operasi utama ketika logging gagal.
- ✅ Permission main-only serta registry command ditambahkan; tidak ada IPC append log dari renderer atau pelebaran akses preview.
- ✅ UI loading/error/refresh/clear acknowledgment, penolakan respons invalid, pengabaian respons usang, dan fixture kosong berlabel diuji.
- ✅ Validasi terbaru: **95 test frontend, 28 test SQL/recovery/ACL, tiga test runner Node**, format/lint/typecheck/build, serta **43 browser E2E** lulus.
- ⏳ Test Rust Activity ditulis dan sumber berhasil diparse/diformat WASM; compile/native persistence/end-to-end belum diverifikasi karena Cargo tidak tersedia.
- ⏳ Approval/apply/check demo, tool model edit/command, dan lifecycle dev server otomatis **belum terhubung secara produksi**. Detail batas dan pekerjaan berikutnya ada di [matriks integrasi](frontend-backend-integration.md); tidak ada flag demo yang diubah menjadi izin produksi.

### Langkah berikutnya

1. Jalankan `npm run check:backend` pada Rust 1.100.1, lalu native test/Clippy/build Windows/Linux. Nomor 2, 6, dan 7 belum boleh dinyatakan lulus native sebelum ini.
2. Periksa hasil test baru: partial write/backpressure, direktori besar/nama non-UTF-8, snapshot root lama, budget worker, dan persistence shell yang tidak melakukan probe ulang di bawah lock.
3. Jalankan gerbang aplikasi terpasang serta prosedur data pada profil sementara per OS; isi bukti aktual, jangan mengganti status dengan hasil fixture.
4. Otomasi native E2E dan pagination penuh direktori tetap pengembangan lanjutan, bukan fitur yang diam-diam diklaim selesai.

Tidak ada estimasi waktu atau klaim seluruh rencana selesai. Checklist besar baru boleh ditandai selesai setelah gerbang terkait benar-benar terpenuhi. Tidak ada commit, push, PR, merge, atau rilis pada batch ini.

### Tindak lanjut PR #7 — 10 Desember 2026

- ✅ Format Rust pada `workspace_tool` diperbaiki; seluruh job Rust pada CI run `48708096140` berhasil melewati `cargo fmt` toolchain terkunci.
- ✅ Diagnostik kegagalan CI dibatasi dan dipecah menjadi anotasi kecil agar detail akhir tidak terpotong; 32 test Python lokal lulus.
- ✅ Job Windows portable lulus. Test headless pada job backend Windows/Linux lulus; ini bukan smoke aplikasi terpasang.
- ⏳ CI belum hijau: Clippy gagal pada kedua job backend dan native Linux; job native Windows gagal pada langkah test headless. Penyebab rinci masih perlu ditindaklanjuti.
- ⏳ Browser Chromium 159: 41/43 test lulus. Dua test panel/composer gagal pada 900/1100px, `.left-toggle` pada 40 ms, delta piksel 66 (batas 5). Assertion tidak dilonggarkan; perlu investigasi rendering sebelum mengklaim selesai.
- PR tetap draft, tidak di-merge. Hasil historis lokal di atas tidak menggantikan hasil CI terbaru ini.

### Perbaikan CI lanjutan PR #7 — 10 Desember 2026

- ✅ API admission worker memakai loop `compare_exchange_weak`: batas empat worker dan pelepasan RAII dipertahankan, kompatibel MSRV 1.92 tanpa lint suppression. API `fetch_update` deprecated pada toolchain CI, sedangkan `try_update` memerlukan Rust 1.95.
- ✅ Helper polling coordinator tidak lagi busy-spin dengan `yield_now`; jeda polling 1 ms memberi worker kesempatan berjalan, dengan deadline dan seluruh assertion tetap dipertahankan.
- ✅ Referensi visual panel mempertahankan layer compositor dengan alpha 0.001 (<1/255), bukan menghapus layer via `visibility:hidden`. Batas perbandingan tetap 5/255. Chromium 159 sebelumnya mengubah rasterisasi teks composer saat layer tetangga dihapus.
- ✅ CI run `48710356574` pada commit `47b14fa`: frontend (43 browser E2E), kedua backend Rust Windows/Linux (test + Clippy), Windows portable, dan native Linux (test, credential lifecycle, Clippy, audit, paket deb/AppImage) lulus.
- ✅ Kontrol positif tambahan lokal sengaja menutupi composer dengan kotak 40×40; perbandingan mendeteksi 1.600 piksel dengan delta 233 pada kedua lebar. Kontrol ini memastikan perbaikan referensi tidak mengabaikan penghalang nyata.
- ✅ `npm run check:frontend` lokal kembali lulus (95 Vitest, 32 Python, tiga test runner, format/lint/typecheck/build); dua tes panel beserta kontrol positif lulus di Chromium 158.
- ✅ Job native Windows juga lulus, termasuk test, lifecycle credential, Clippy, audit dan build NSIS. Seluruh enam job run `48710356574` hijau.
- ⏳ Kontrol positif terbaru perlu validasi CI setelah push. Smoke aplikasi terpasang Windows/Linux tetap belum dijalankan; hasil build bukan bukti smoke.
