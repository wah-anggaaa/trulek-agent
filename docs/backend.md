# Backend — cakupan, batas keamanan, dan verifikasi saat ini

> Dokumen ini diringkas pada 14 Desember 2026: hanya status dan batas yang masih berlaku yang dipertahankan. Narasi checkpoint historis (B1/B2/Backend1/Backend2/R20/R21, audit pra-merge) dihapus dari sini dan tersimpan di riwayat git serta komentar PR terkait.

## R22 current — combined homepage tools (automated checks verified)

Ini adalah cakupan aktif saat ini. Bukan coding agent fitur-lengkap. **Tidak ada merge/rilis/deploy tanpa persetujuan eksplisit pengguna.**

- **Terminal pengguna:** native Unix PTY / Windows ConPTY, xterm dimuat saat dipakai, maksimal 4 sesi, environment/cwd persisten, default shell independen atau pemilihan sesi baru eksplisit, resize, ring output 1 MiB/sesi, poll 32 KiB, tulis 4 KiB. Peringatan izin host eksplisit sebelum memulai. Berpindah proyek/default tidak memindahkan atau mematikan shell yang berjalan; terminal menampilkan cwd aslinya. Tutup aplikasi mematikan process group/Windows Job Object yang dimiliki. Ini **bukan OS sandbox**; keturunan Unix yang lolos tidak dijamin tertampung. Input gagal/parsial tidak dimainkan ulang; renderer menghentikan antrean input setelah error.
- **Chat teks:** startup native memilih `DesktopCredentialStore` + `LiveTextTransport` di Windows/Linux. Pesan hanya dikirim saat Send, memakai konfigurasi dan kunci OS tersimpan; tidak ada permintaan startup atau akses file/shell/tool otomatis. Protokol SSE OpenAI-compatible, Anthropic Messages, dan Gemini punya jalur header/body/parsing native; origin kustom mempertahankan HTTPS publik/DNS pinning, tanpa proxy/redirect/retry. Termasuk dalam katalog bukan bukti setiap model mendukung protokol teks ini. Kredensial/jaringan provider nyata belum diverifikasi di sini.
- **Kunci:** Windows Credential Manager / Linux Secret Service dengan operasi berbatas, tanpa fallback/readback plaintext buatan aplikasi. Layanan terkunci/tidak tersedia gagal secara aman. Pengecekan ukuran kunci Linux terjadi setelah decode DBus hulu; salinan secret library/HTTP/OS tidak dijamin ter-zeroize. Fixture legacy management-only/disabled tetap fail-closed dan bukan pemilih produksi.
- **Lampiran:** pemilihan file eksplisit browser/native, hanya UTF-8 teks, maksimal 4 file / 48 KiB total; binary, UTF-8 rusak, dan nama file kredensial umum ditolak. Ini **bukan deteksi isi rahasia**: pengguna wajib meninjau isi. Teks/nama dikutip-JSON sebagai data tidak tepercaya, hanya disertakan saat Send, lalu disimpan dengan pesan sesi tersebut.
- **Changes:** refresh eksplisit Git status + diff ter-track vs HEAD (fallback staged untuk HEAD belum lahir), 1 MiB per subprocess / deadline 5 detik, tanpa shell, pager, penulisan index opsional, fsmonitor, eksekusi diff/textconv eksternal, submodule, atau clean/process filter terkonfigurasi. Git ditemukan lewat entri PATH absolut kanonik di luar proyek. Semua transport remote Git / lazy object fetching ditolak, termasuk override konfigurasi repo. Tidak ada UI commit/stage/tulis. Membutuhkan Git dan root proyek terpilih = Git top-level.
- **Preview:** HTML terpilih memakai `srcdoc` sandboxed tanpa script/form dengan CSP restriktif; tanpa aset relatif. Aplikasi penuh memakai dev server yang dijalankan eksplisit via terminal pengguna dan port lokal eksplisit 1024–65535; membuka jendela native `project-preview-*` terpisah, **bukan** iframe main yang berprivilese. Jendela preview tidak memiliki capability main; maksimal 4 preview terbuka. Tidak ada start/stop server otomatis, akses tool AI, atau jaminan port milik proyek tertentu.
- **Activity:** metadata operasi dari enum tertutup, maksimal 100 entri nama/waktu/hasil; tanpa argumen, string perintah, teks chat/lampiran, isi file, atau kunci. Bukan transkrip audit persisten. Pencatatan best-effort. Clear hanya membersihkan tampilan ini.

**Bukti terverifikasi:** frontend unit, typecheck/lint/build/format, SQL, inventaris lisensi, dan npm audit lulus lokal; browser E2E termasuk ID/EN, lampiran Send, Changes, sandbox preview statis, IPC port/jendela eksplisit, Activity, terminal konfirmasi/input/resize/close, dan axe. Sumber fitur `50ba0b8` lulus [CI48609603077](https://github.com/wah-anggaaa/trulek-agent/actions/runs/48609603077) semua lima job (test Rust Windows/Linux, PTY/ConPTY nyata, Clippy ketat, audit, paket terkunci). Cargo tidak tersedia lokal; bukti native adalah eksekusi CI nyata. Screenshot/fixture IPC bukan smoke native/provider.

**Belum selesai:** runner per-perintah AI dengan UI approval, tool/edit file otomatis, lifecycle dev-server otomatis, aset relatif preview statis, attachment gambar/PDF, serta smoke aplikasi terpasang Windows/Linux penuh. Default shell AI tersimpan tetapi belum dipakai tool eksekusi mana pun.

**Gerbang wajib sebelum rilis:** smoke aplikasi terpasang dan provider nyata — belum lulus, tidak dapat digantikan oleh CI paket/screenshot.

## Penyimpanan dan migrasi

`Storage::open` melakukan migrasi transaksional v0/v1/v2→v3, mengaktifkan foreign keys per koneksi, dan menolak versi di atas 3. Migrasi gagal harus me-rollback tabel bersama versi skema.

- Sesi: UUID opasional, ID proyek opsional yang disetujui, judul, locale, backend, mode akses, urutan pembuatan. `None` benar-benar tanpa proyek, bukan semua proyek.
- Hanya `builtin` diterima. Read-only dan Workspace adalah pilihan enum tersimpan; Workspace adalah default IPC. Full host sengaja ditolak sampai ada kebijakan konfirmasi eksplisit. Tidak ada tool yang dieksekusi.
- Turn: UUID, ID sesi, ordinal monotonik, teks user/assistant, state, kategori error aman. Setiap sesi maksimal satu turn `running` (unique index).
- State: running → completed/failed/cancelled, atau interrupted setelah pemulihan yatim eksplisit. Update terminal dan delta terlambat tidak dapat mengubah turn terminal.
- SQL terparameterisasi; error/URL/kredensial arbitrer tidak punya kolom error.
- Referensi sesi mencegah pemangkasan proyek terbaru menghapus identitas proyeknya. Daftar terbaru menampilkan maksimal 20 entri.

Teks chat adalah **plaintext lokal di SQLite app-data**, bukan brankas terenkripsi. Tidak ada ingest konten file otomatis, kredensial, kunci provider, atau error provider mentah yang disimpan. Chat text dapat mengandung konten sensitif yang diketik pengguna.

## Batas dan lifecycle

- Input nonblank, tanpa NUL, maksimal 64 KiB byte UTF-8.
- Output maksimal 256 KiB dan 4.096 chunk, termasuk chunk kosong.
- Konteks: maksimal 40 turn selesai satu sesi, input + history maksimal 256 KiB. Retain suffix terbaru yang berurutan, tidak pernah teks gagal/parsial atau sesi lain. Ini batas byte, **bukan** jaminan token model.
- Halaman sesi: 50. Riwayat: maksimal 20 turn dan 1 MiB teks/halaman, menaik; lanjutkan dengan ordinal terakhir yang dikembalikan.
- Deadline provider: nonzero, maksimal 600 detik. `Control` cloneable dan aman dibatalkan lintas thread; pembatalan memenangkan race. Adaptor harus mengamati `Control` selama I/O tertunda — trait tidak dapat memaksa membunuh provider yang tidak kooperatif.
- EOF tanpa Done eksplisit, data NUL, atau respons sukses kosong adalah kegagalan protokol. Chunk yang ditolak karena batas tidak dipancarkan/disimpan. Teks parsial tersimpan tetap ada saat gagal/batal.
- Setiap delta dan state terminal disimpan sebelum event terkait dipancarkan. Kegagalan storage mengembalikan error aman tanpa event teks/palsu. Tidak ada retry/resend otomatis atau duplikasi pesan pengguna.

`interrupt_orphaned_turns` eksplisit dan **tidak dipanggil saat koneksi dibuka maupun diekspor ke renderer**. Pemanggilnya harus lebih dulu menegakkan kepemilikan eksklusif app/worker.

## Transport kredensial dan HTTP

Adapter backend mengimplementasikan Windows Credential Manager dan Linux Secret Service (sesi DH-terenkripsi), plus streaming chat-completions HTTPS origin tetap. Tidak ada fallback kunci environment/file/SQLite. Buffer secret milik Rust ter-zeroize saat drop; itu bukan jaminan untuk setiap salinan HTTP/DBus/OS atau memori proses terlindungi. Linux Secret Service membatasi kunci yang dikembalikan setelah decode DBus hulu; batas prealokasi ketat tidak dijamin.

HTTP memakai verifikasi sertifikat sistem, tanpa proxy/redirect/retry otomatis atau auto-decompression, deadline/cancel polling, batas konteks/output/event/wire, dan mewajibkan penanda completion spesifik protokol — EOF bukan sukses. Mock HTTP loopback nyata dan test native-store ephemeral terpisah dari smoke aplikasi terpasang. Injeksi loopback test-only tidak terekspos di produksi. Deadline/drop pemanggil memakai pool worker tetap 4 dan channel 4-frame berbatas; panggilan OS DNS/TLS yang macet mempertahankan slotnya — tidak ada badai worker pengganti atau antrean tak berbatas. Ini bukan pemutusan paksa OS; shutdown/drain dan kegagalan platform nyata tetap menjadi gerbang.

## Kepemilikan coordinator dan revocation

`ChatRuntime::open_owned` mengambil lock sidecar OS eksklusif kooperatif SEBELUM migrasi/pemulihan; `open` legacy memegang lock shared tanpa pemulihan. Clone Control turn/transport mempertahankan lock hingga benar-benar keluar; shutdown menutup admission dan meminta pembatalan tanpa join. Hanya path app-data lokal tepercaya yang didukung — bukan sidecar bermusuhan, alias hardlink, filesystem jaringan, atau penulis SQLite mentah. Startup desktop mengambil kepemilikan ini SEBELUM koneksi Storage mana pun. Permission direktori data Unix diperketat ke 0700; symlink/reparse/non-direktori ditolak. Kebijakan ACL Windows diwarisi/ancestor/local-FS dan perilaku aplikasi terpasang tetap butuh tinjauan.

Replace/delete melalui vault yang SAMA mencabut lease sebelumnya dan transport HTTP yang sudah dibangun sebelum percobaan native, termasuk penulisan gagal/tidak pasti. Koordinator milik aplikasi memserialisasi mutasi config/kunci, mencabut epoch + membatalkan sebelum mutasi, dan memblokir admission setelah kegagalan sampai mutasi eksplisit berikutnya berhasil. Token shutdown bersama juga mencabut Control turn selesai yang lepas. Ini BUKAN revocation lintas-vault global, transaksi config/kunci atomik, pemutusan wire paksa, atau penghapusan memori salinan hulu. Panic worker diakui dengan cleanup tertarget; redaction panic-hook, kontainment abort/double-panic, dan smoke IPC native tetap terbuka.

Pengiriman event native berbasis pull: 4 tiket termasuk selesai-belum-diack, 64 frame/tiket, 32 event/poll, acknowledgment eksplisit ber-scoped ID setelah hasil worker nyata. Tidak ada thread forwarding per-turn atau antrean push webview tak berbatas. Overflow meminta pembatalan; history/hasil adalah sumber kebenaran, bukan event terminal yang hilang. Event (turn_started/text_delta/turn_completed/turn_failed/turn_cancelled) adalah notifikasi; turn tersimpan adalah sumber kebenaran durable. Urutan reset per turn; tidak ada janji replay/event journal.

## Verifikasi

```sh
npm run test:backend:sql
# Membutuhkan toolchain Rust; dijalankan lewat CI Windows/Linux:
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
```

- Python hanya **test harness** untuk file `.sql` produksi (`include_str!`), bukan runtime aplikasi atau reimplementasi runner. Gate native tetap pada CI Rust.
- Mock Rust mencakup urutan event Unicode/reopen, kegagalan parsial, race pembatalan, batas byte/chunk, penolakan EOF/empty/NUL, isolasi/budget konteks, retensi proyek, konflik turn aktif, persist-sebelum-event, kegagalan storage, paginasi, dan migrasi v1.
- Bukti native terbaru ada pada run CI yang ditautkan di bagian R22; "ditulis" bukan "lulus". Smoke aplikasi terpasang dan provider nyata tetap wajib sebelum rilis.
