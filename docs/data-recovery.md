# Backup, pemulihan, dan penghapusan data lokal

TRULEK menyimpan metadata proyek, pengaturan, metadata Activity (jenis operasi/waktu/hasil), dan teks percakapan/attachment yang sudah dikirim dalam **plaintext** SQLite. Database bukan vault terenkripsi. Workspace asli tidak disalin ke direktori aplikasi. Lindungi backup seperti data sensitif lainnya.

## Lokasi

Identifier aplikasi: `app.trulek.desktop`; nama database: `trulek.sqlite3`.

- Windows: biasanya `%APPDATA%\app.trulek.desktop\trulek.sqlite3`.
- Linux: biasanya `$XDG_DATA_HOME/app.trulek.desktop/trulek.sqlite3`, atau `~/.local/share/app.trulek.desktop/trulek.sqlite3` bila XDG_DATA_HOME tidak diatur.

Resolusi aktual mengikuti direktori data OS melalui Tauri. Periksa lokasi pada profil pengguna yang menjalankan aplikasi; jangan menganggap folder di profil lain sebagai data aktif. Bila tidak ditemukan, jangan membuat database kosong sebagai pengganti untuk menutupi masalah startup.

## Backup aman

1. Simpan pekerjaan di shell, tutup seluruh jendela TRULEK dan pastikan prosesnya berhenti. Penutupan aplikasi mengakhiri terminal miliknya; proses Unix yang telah melepaskan diri mungkin tetap hidup.
2. Salin **seluruh direktori data aplikasi** ke folder backup bertanggal di lokasi privat. Jangan memindahkan atau menimpa sumber.
3. Sertakan file pendamping SQLite bila ada (`-wal`, `-shm`, journal). Jangan mencampur file dari waktu backup berbeda. Jangan menyalin database aktif secara sembarang; backup online memerlukan SQLite Backup API yang saat ini tidak disediakan UI.
4. Lindungi izin akses dan enkripsi media backup bila diperlukan. Jangan unggah backup ke issue, chat publik, atau repositori.
5. Catat versi aplikasi yang membuat backup. Opsional: pada salinan backup saja, gunakan `sqlite3 trulek.sqlite3 'PRAGMA integrity_check;'`; hasil yang diharapkan `ok`. Pemeriksaan ini bukan bukti bahwa semua data aplikasi semantik valid.

Backup direktori data **tidak menyertakan API key** yang disimpan di Windows Credential Manager/Linux Secret Service.

## Pemulihan

1. Tutup semua proses TRULEK. Buat backup terpisah dari direktori data yang sekarang, sekalipun dianggap rusak.
2. Gunakan versi aplikasi yang kompatibel dengan skema backup. Saat ini kode menolak `user_version` lebih besar dari 3; periksa kode untuk versi aplikasi yang dipakai. Jangan mengedit `user_version` atau memaksa downgrade.
3. Pindahkan direktori data sekarang ke lokasi privat terpisah. Kembalikan satu set backup lengkap ke lokasi data aplikasi; jangan menumpuk database lama dengan WAL/journal dari database lain.
4. Pastikan direktori dimiliki pengguna yang menjalankan aplikasi; di Unix gunakan izin privat (direktori 0700). Jangan membuka izin global untuk mengatasi kegagalan.
5. Jalankan aplikasi, periksa proyek dan riwayat, lalu aktivasi ulang workspace melalui pilihan pengguna. Path proyek pada mesin lain mungkin sudah tidak valid.
6. Jika gagal, hentikan aplikasi dan pertahankan kedua salinan. Catat versi aplikasi, OS, dan kode error aman. Jangan mengunggah database atau kredensial untuk diagnosis.

Turn yang sempat berjalan dapat menjadi interrupted saat pemulihan kepemilikan runtime. Jangan mengulang prompt otomatis: permintaan lama mungkin sudah diterima provider dan menimbulkan biaya.

## Penghapusan dan kredensial

- Untuk reset data aplikasi: tutup aplikasi, backup jika masih diperlukan, lalu hapus direktori data aplikasi yang telah dipastikan benar. Ini menghapus riwayat, pengaturan dan daftar proyek lokal, **bukan file workspace**.
- Untuk menghapus key: gunakan penghapusan key untuk preset/custom origin yang tepat melalui Settings sebelum reset. Jika aplikasi tidak dapat dibuka, gunakan pengelola kredensial OS dengan hati-hati; jangan menghapus seluruh vault atau kredensial aplikasi lain.
- Penghapusan entri lokal bukan pencabutan key pada provider. Jika key terekspos, cabut/rotasi melalui provider.
- Uninstall/reset database tidak dijamin menghapus kredensial OS atau backup. Hapus backup terpisah bila diminta; penghapusan biasa bukan jaminan secure erase pada SSD/cloud backup.

## Batas verifikasi

Panduan ini mengikuti jalur storage dan proteksi startup dalam kode. Tiga rehearsal offline di `tests/backend/test_data_recovery.py` sudah lulus pada sandbox Linux: backup direktori setelah koneksi ditutup dan pemulihan ke direktori bersih, penyalinan database WAL setelah ditutup, serta penolakan skema masa depan oleh harness SQL tanpa mengubah byte database. Test memeriksa integritas, metadata, Unicode, turn selesai/output parsial, penyimpanan salinan sebelum restore, dan workspace yang tetap utuh. Semua memakai direktori sementara, tidak menyentuh profil asli atau credential store.

Jalankan ulang dengan `python3 -B -m unittest discover -s tests/backend -v` (Windows: `python -B -m unittest discover -s tests/backend -v`). Workflow Windows portable juga dijadwalkan menjalankan test ini pada CI berikutnya; belum ada hasil Windows baru pada batch ini.

Ini bukan test migrasi Rust atau pemulihan orphan runtime: turn running dalam salinan tetap running sampai runtime native melakukan recovery. Tidak ada klaim pengujian penyalinan database aktif. Backup/restore lewat aplikasi terpasang pada Windows/Linux belum diverifikasi pada batch ini. Gunakan profil OS sementara dan data sintetis untuk [smoke test](desktop-smoke.md), jangan data pengguna asli.
