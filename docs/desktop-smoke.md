# Smoke aplikasi desktop terpasang — gerbang sebelum rilis

**Status: belum dijalankan pada batch ini.** Checklist ini bukan hasil lulus. Browser fixture, Rust test, dan paket yang berhasil dibangun tidak menggantikan langkah berikut.

Gunakan VM/profil OS sementara, workspace dan riwayat sintetis, tanpa API key produksi. Jalankan terpisah di Windows dan Linux. Jika perlu key, gunakan key uji khusus dengan kuota minimum; jangan masukkan ke screenshot/log.

## Rekaman hasil per OS

Isi untuk setiap eksekusi: commit SHA, OS/versi, versi WebView2/WebKitGTK, versi/nama paket dan hash SHA-256, waktu UTC, penguji, hasil tiap langkah, lokasi artefak privat yang sudah disunting, serta langkah yang terblokir. Hasil awal: Windows **belum dijalankan**, Linux **belum dijalankan**.

## Checklist

- [ ] Instal NSIS pada Windows / DEB atau AppImage pada Linux. Catat jenis paket yang benar-benar diuji.
- [ ] Jalankan dari hasil instalasi, bukan Vite atau `tauri dev`. Pastikan tidak membutuhkan dev server frontend.
- [ ] Pilih folder sintetis lewat dialog native, baca file UTF-8, pastikan symlink/out-of-root/binary ditolak.
- [ ] Buat sesi, ubah bahasa, tutup aplikasi dan buka lagi. Verifikasi metadata dan riwayat sintetis yang tersedia tetap tersimpan. Jangan menyebut test riwayat live lulus bila tidak ada turn yang benar-benar tersimpan.
- [ ] Buka terminal hanya setelah konfirmasi. Uji variabel lingkungan antarperintah, input Unicode, resize, dua sesi, dan close. Verifikasi proses anak yang dimiliki dihentikan; jangan menganggap proses Unix yang melepaskan diri pasti terkurung.
- [ ] Jalankan server lokal dari workspace uji, buka preview lewat port eksplisit. Uji dari konten preview bahwa pemanggilan command utama seperti `snapshot` tidak mendapat akses IPC. Ketiadaan objek API JS saja bukan bukti ACL: sertakan percobaan invoke aktual jika harness mendukungnya.
- [ ] Tutup preview dan aplikasi; pastikan proses milik aplikasi tidak tertinggal tanpa penjelasan.
- [ ] Dengan credential store terkunci/tidak tersedia, operasi key/catalog gagal dengan pesan aman tanpa fallback plaintext atau kebocoran diagnostik. Pulihkan store dan pastikan aplikasi dapat digunakan kembali.
- [ ] Jalankan backup/restore memakai [panduan data](data-recovery.md), lalu verifikasi metadata/riwayat sintetis. Uji juga penolakan salinan database dengan versi skema masa depan; jangan mengubah database profil asli.
- [ ] Periksa screenshot/log tidak memuat key, path privat, isi percakapan asli, atau file backup.

## Otomasi lanjutan

Belum ada native E2E runner baru pada batch ini. Evaluasi dukungan driver untuk WebView2 dan WebKitGTK di runner CI yang dipakai, isolasi profil, dan stabilitas dialog native sebelum menambah job. Jangan menggunakan fixture `VITE_ENABLE_PREVIEW_FIXTURES` untuk menandai checklist ini lulus. Sampai otomasi tersedia, hasil manual per OS wajib dilampirkan sebelum rilis; item terblokir tetap belum selesai.
