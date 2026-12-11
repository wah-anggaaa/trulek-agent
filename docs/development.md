# Pengembangan dan validasi lokal

Panduan operasional saat ini. Checkpoint CI lama di `backend.md` adalah arsip bukti untuk commit yang disebutkan, bukan bukti untuk checkout baru.

## Prasyarat

| Kebutuhan        | Versi/lingkungan                                                                                                                     |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| Frontend         | Node >=22.12, npm; CI menggunakan Node 22.22.3                                                                                       |
| Test SQL         | Python 3 (`python3` tersedia di PATH, termasuk pada Windows)                                                                         |
| Backend          | Rust sesuai `rust-toolchain.toml` (1.100.1), rustfmt, Clippy                                                                         |
| Browser E2E      | Chromium Playwright dan library sistemnya                                                                                            |
| Desktop Linux    | WebKitGTK 4.1, build-essential, libssl, librsvg, libxdo, libayatana-appindicator, patchelf; lihat daftar paket aktual di workflow CI |
| Desktop Windows  | MSVC build tools/Windows SDK, WebView2; konfigurasi Tauri Windows                                                                    |
| Credential Linux | Secret Service melalui sesi D-Bus; service terkunci/tidak tersedia harus gagal aman                                                  |

## Jalur singkat

```sh
npm ci
npm run check:frontend
npm run check:backend
# Gabungan keduanya, berhenti pada pemeriksaan pertama yang gagal:
npm run check
```

`check:frontend` menjalankan format-check, test runner validasi (`test:checks`), lint, typecheck, seluruh unit test sekali jalan, SQL test, dan build. `check:backend` menjalankan Rust fmt check, test headless dan Clippy dengan `--locked`. Tidak ada auto-format, reset data, atau pembaruan dependency/lockfile. Build/test dapat menulis artefak terabaikan seperti `dist/` dan `target/`; instalasi compiler/dependency mungkin memerlukan jaringan.

Jika Python hanya tersedia sebagai `python`, sediakan alias/executable `python3` sesuai lingkungan sebelum menjalankan script SQL. Script tidak diam-diam melewati pemeriksaan yang tidak tersedia.

## Pemeriksaan tambahan sebelum integrasi/rilis

```sh
npx playwright install chromium
# Linux mungkin memerlukan: npx playwright install --with-deps chromium
npm run test:e2e
npm run licenses
npm audit --audit-level=high
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
npm run tauri -- build -- --locked
```

Perintah native membutuhkan library desktop. CI juga menjalankan audit advisory/lisensi Rust dan packaging per OS; `npm run check` bukan pengganti seluruh workflow CI. Browser E2E menggunakan fixture dan tidak membuktikan IPC/ACL native. Jalankan [smoke desktop](desktop-smoke.md) sebelum rilis.

## Navigasi daftar berbatas

- Daftar sesi menampung maksimal 250 baris. Muat sesi berikutnya menggeser jendela ke sesi lebih lama; refresh mengembalikan daftar ke awal.
- Riwayat menampung maksimal 200 turn / 2 MiB. Saat batas tercapai, bagian paling awal dilepas dari tampilan, bukan database. Tombol giliran berikutnya tetap tersedia; refresh kembali ke halaman awal.
- Turn live baru tetap diprioritaskan dalam jendela riwayat. Memuat ulang halaman awal memungkinkan penelusuran ulang bagian yang telah terlepas.
- Input terminal yang hasil pengirimannya tidak pasti tidak diulang. Tutup terminal tersebut dan buat sesi baru; ini juga mengakhiri proses yang dimiliki terminal.

## Listing workspace dan konkurensi I/O

Kontrak `list_directory` sekarang mengembalikan `{ entries, truncated, skippedEntries }`, bukan array langsung. Frontend, adapter IPC, fixture, dan stub E2E harus diperbarui bersama backend.

- Aktivasi hanya memeriksa akses direktori; tidak mensyaratkan seluruh namanya bisa ditampilkan.
- Listing memindai maksimal 2.000 entri dan memeriksa satu entri tambahan untuk penanda truncation. Hasil yang diterima kemudian diurutkan. Ini bukan pagination atau snapshot global yang stabil; pilihan awal mengikuti urutan filesystem.
- Nama non-UTF-8/nama yang ditolak validasi path portabel dan entri yang hilang saat stat dilewati dengan penghitung. Tidak dibuat nama pengganti yang ambigu. `skippedEntries` hanya menghitung entri yang dipindai, bukan total direktori.
- UI menjelaskan daftar terpotong; filter hanya mencari entri yang dimuat. File di luar potongan ini belum dapat dijangkau melalui listing tersebut. Pagination penuh tetap pengembangan lanjutan.
- Capability workspace disalin sebagai snapshot `Arc` di bawah lock layanan, lalu read/list/reviewed-file I/O dilakukan di luar lock. Request yang telah diterima boleh selesai pada root lama setelah proyek berganti; tidak boleh beralih target ke root baru. Request baru tetap harus mendapat otorisasi root aktif.
- Budget bersama maksimal empat worker mencakup read/list, aktivasi, persiapan file reviewed, Git Changes, dan deteksi shell. Permit tetap dimiliki worker sampai benar-benar selesai; ini bukan timeout/pembatalan syscall filesystem.
- Spawn terminal dilakukan setelah melepas lock layanan, dengan registry terminal terpisah. Lock database tetap melindungi operasi SQLite; tidak ada klaim semua I/O OS selalu dapat dibatalkan atau terminal registry bebas blokir.
- Backend terminal kini melatch error/partial write untuk umur terminal, bukan hanya umur renderer. Membuka ulang tab/renderer tidak membenarkan replay; mulai terminal baru untuk input baru.

Implementasi Rust dan test barunya masih memerlukan compile/test/Clippy native pada toolchain repository. Formatting WASM di lingkungan tanpa Cargo bukan pengganti pemeriksaan itu.

## Regression test portabel tambahan

`tests/backend/test_data_recovery.py` melatih prosedur backup/restore offline dengan SQL produksi dan data sementara. Test ini ikut `test:backend:sql` dan `check:frontend`; tidak menjalankan backend Rust atau memulihkan credential store. Job `portable-windows` menjalankan SQL/recovery serta Node check-runner tanpa memerlukan Cargo atau instalasi npm. Penambahan job bukan hasil lulus Windows sampai workflow benar-benar dieksekusi.

Saat membuat sesi baru pada jendela daftar yang sudah penuh, cursor mempertimbangkan baris terakhir yang tergeser agar tetap dapat dimuat kembali. Peringatan jendela riwayat terpotong bertahan sampai refresh eksplisit, termasuk setelah halaman akhir kosong.

Terminal menunggu poll output pertama sebelum menerima input. Jika tab/bahasa berganti saat paste masih mengantre atau menunggu jawaban IPC, sesi ditandai memiliki input tidak pasti; sisa chunk tidak dikirim dan membuka ulang tab tidak mengaktifkan kembali input. Ini proteksi renderer, bukan klaim bahwa OS membatalkan byte yang sudah diterima.
