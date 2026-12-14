# Implementation progress

> Diringkas 14 Desember 2026. Narasi checkpoint historis (R13–R22, Backend1/Backend2, UI Rev01–04, percobaan CI lama) dihapus dari sini dan tersimpan di riwayat git serta komentar PR. Status teknis per area: [integrasi frontend-backend](frontend-backend-integration.md), [batas backend](backend.md), [rencana peningkatan](rencana-peningkatan.md).

## Status terkini — R22 + integrasi Activity (14 Des 2026)

- **Terminal:** native PTY/ConPTY interaktif, maksimal 4 sesi, resize, ring output 1 MiB, blokir input setelah error/overflow dengan peringatan hasil tidak pasti tanpa replay.
- **Chat teks:** ticket lifecycle native (Send/Stop/recovery), delta terurut, batas 64 KiB input / 256 KiB output; adapter SSE OpenAI-compatible, Anthropic, Gemini; read-mode opt-in maksimal 4 file dengan satu persetujuan daftar path; mode review proposal tanpa Apply; Apply satu-file native tersambung tetapi belum siap rilis umum.
- **Kunci:** Windows Credential Manager / Linux Secret Service, tanpa fallback plaintext; katalog model via saved-key fetch dengan pagination berbatas.
- **Workspace:** reader plaintext, listing berbatas 2.000 entri dengan metadata truncation/skipped, Git Changes read-only, preview statis sandboxed + jendela preview aplikasi terpisah, Activity 100 entri via IPC ke SQLite.
- **Sesi/riwayat:** jendela 250 baris sesi (paging lanjutan), riwayat 200 turn / 2 MiB yang mengutamakan suffix terbaru, kursor konsisten, tanpa duplikasi.
- **UI:** shell referensi ID/EN, panel dapat dilipat, Settings melayang, aksesibilitas keyboard + axe, reduced-motion.

Bukti: seluruh check lokal hijau (Vitest 131, SQL/ACL/recovery Python 35, test runner Node 6, format/lint/typecheck/build, lisensi, audit); E2E browser 46/46. Bukti native batch ini: [CI 49280174328](https://github.com/wah-anggaaa/trulek-agent/actions/runs/49280174328) pada commit `c10c2f5` lulus enam job (test Rust headless + native Windows/Linux termasuk fault-injection terminal & workspace besar, Clippy ketat, audit, paket NSIS/DEB/AppImage terkunci). Run final [49281373271](https://github.com/wah-anggaaa/trulek-agent/actions/runs/49281373271) (head dokumentasi `977614f`) lulus 6/6 job yang sama. PR #11 disetujui pemilik untuk di-merge 14 Des 2026. Screenshot bukti ada di Drive `trulek-ss` (semua berwatermark sintetis).

## Gerbang yang belum lewat

1. **Smoke aplikasi terpasang Windows/Linux** — belum pernah dijalankan; checklist di [desktop-smoke.md](desktop-smoke.md). Wajib sebelum rilis.
2. **Smoke provider nyata** — kredensial/jaringan asli belum diuji; pengiriman chat nyata belum diklaim lulus.
3. **Native E2E otomatis** — E2E Playwright masih berbasis fixture browser, bukan WebView/IPC native.
4. **Tool AI produksi:** runner per-perintah + UI approval, auto file-edit, lifecycle dev-server otomatis, aset relatif preview statis, attachment gambar/PDF — lihat [rencana coding agent produksi](rencana-coding-agent-produksi.md).
5. **Verifikasi Rust lokal** — Cargo tidak tersedia di sandbox pengembangan ini; semua klaim native berasal dari CI.

## Langkah berikutnya

1. Jalankan `npm run check:backend` pada Rust terkunci, lalu native test/Clippy/build Windows/Linux untuk perubahan yang belum punya bukti native.
2. Periksa test baru: partial write/backpressure, direktori besar/nama non-UTF-8, snapshot root lama, budget worker, persistensi shell tanpa probe ulang di bawah lock.
3. Jalankan gerbang aplikasi terpasang dan prosedur data pada profil sementara per OS; isi bukti aktual, jangan mengganti status dengan hasil fixture.
4. Otomasi native E2E dan pagination penuh direktori tetap pengembangan lanjutan.

Tidak ada klaim seluruh rencana selesai. Checklist besar hanya boleh ditandai selesai setelah gerbang terkait benar-benar terpenuhi. Tanpa merge/rilis/deploy tanpa persetujuan pengguna.
