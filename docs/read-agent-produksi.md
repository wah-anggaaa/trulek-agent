# Read agent produksi — satu file dengan persetujuan

Status: implementasi opt-in tersedia di jalur native; verifikasi CI dan provider nyata dilaporkan terpisah. Ini bukan demo Apply/Check dan tidak memberi izin tulis atau command.

## Cara memakai

1. Buka proyek dan pilih/buat sesi proyek dengan mode read-only.
2. Konfigurasikan provider/model serta key melalui Pengaturan. Chat biasa tetap text-only secara default.
3. Centang **Izinkan AI meminta baca satu file proyek untuk tugas ini**, tulis tugas (misalnya `Jelaskan README.md`), lalu Kirim. Opsi kembali tidak tercentang setelah percobaan Send; tidak menjadi izin permanen.
4. Backend mengirim tugas dan instruksi perencanaan ke provider. Jika model meminta file, kartu persetujuan menampilkan path relatif. **File belum dibaca pada tahap ini.**
5. **Baca dan kirim ke provider** menyetujui satu pembacaan file tersebut (maksimal 16 KiB). Isinya dikirim ke provider yang telah dikonfigurasi, sebagai data tidak tepercaya, untuk menghasilkan jawaban. File sumber biasa juga dapat berisi rahasia: tinjau path dan kebijakan data provider sebelum menyetujui.
6. **Tolak baca** membatalkan turn. Stop juga membatalkan pekerjaan; timeout total termasuk waktu menunggu keputusan adalah 120 detik.

Jika model menjawab langsung, tidak ada file dibaca. Jika model tidak mematuhi format perencanaan, tidak ada fallback yang mengeksekusi teks bebas. JSON yang bukan permintaan `read_file` ditampilkan sebagai jawaban biasa; permintaan `read_file` yang invalid ditolak. Tidak ada directory listing otomatis, pencarian banyak file, edit, Apply, Check atau command.

## Protokol dan batas

Ini menggunakan **pertukaran perencanaan teks terbatas**, bukan protokol function/tool calling native OpenAI/Anthropic/Gemini. Adapter HTTP text yang ada tetap menolak frame function/tool native. Model menerima instruksi agar menghasilkan objek JSON `{"name":"read_file","arguments":{"path":"README.md"}}` atau jawaban normal.

Respons perencanaan dibuffer maksimum 8.192 byte UTF-8 dan tidak ditampilkan sebagai stream token. Jika satu read disetujui, respons kedua menggunakan stream jawaban biasa. Maksimum dua permintaan provider untuk satu tugas; keduanya memakai kontrol pembatalan/revokasi dan kebijakan origin/credential adapter yang sama. Tidak ada retry provider otomatis. Ini dapat menambah biaya satu request per tugas. Dukungan instruksi JSON dan kualitas jawaban model/provider nyata belum dibuktikan hanya dengan stub.

Prompt gabungan tetap dibatasi 65.536 byte, termasuk instruksi dan JSON file; input dekat batas dapat ditolak, bukan dipotong diam-diam. File dibaca setelah keputusan, bukan snapshot yang sudah dibuka sebelumnya di reader. Perubahan eksternal sebelum pembacaan bisa memengaruhi isi yang dikirim. Persetujuan ini adalah izin membaca path tersebut saat tindakan dijalankan, **bukan persetujuan diff atau izin menulis snapshot**.

## Batas keamanan backend

- Root berasal dari capability proyek aktif; sesi dimuat dari SQLite. Renderer/model tidak mengirim root ambient.
- `ReadTool` yang sama menegakkan path relatif, penolakan symlink/out-of-root, nama sensitif umum, UTF-8, ukuran, deadline dan pembatalan. Daftar nama sensitif bukan detektor semua rahasia.
- Permintaan persetujuan memperoleh UUID backend. Keputusan harus cocok dengan request, turn dan sesi pending; konsumsi sender sekali pakai mencegah replay.
- Approve memeriksa generasi capability di bawah mutex Service yang sama dengan aktivasi proyek. Beralih proyek, termasuk kembali ke path semula, tidak mengesahkan request generasi lama. Pengguna masih dapat menolak/Stop request lama.
- Operasi yang sudah disetujui terhadap capability lama dapat selesai setelah perpindahan berikutnya; tidak dapat dialihkan ke root baru.
- Approval menunggu di worker runtime, bukan thread UI/async executor. Tidak memegang Service selama disk/provider I/O. Jumlah turn/ticket tetap dibatasi coordinator.
- IPC `decide_project_read` dilindungi permission khusus, hanya jendela `main`; tidak ada payload path atau byte file dari renderer pada keputusan.
- Tidak ada persetujuan permanen di database. Restart proses tidak menjalankan ulang permintaan, read, atau provider secara otomatis. Metadata ticket pending memungkinkan UI memuat ulang request yang masih hidup pada proses yang sama.
- Snapshot file dikirim hanya ke request lanjutan dan tidak ditambahkan sebagai transkrip tool terstruktur di history. Teks tugas dan jawaban tetap disimpan lewat mekanisme turn biasa; jawaban model dapat mengutip file. Ini bukan audit tool persisten atau jaminan penghapusan data di provider.

## Verifikasi

Test Rust menggunakan workspace dan SQLite sementara dengan provider sintetis: consent sekali pakai, request/turn/session cocok, capability berubah, deny/Stop, pembersihan pending, path sensitif/traversal, pembatasan respons, jawaban tanpa read dan aliran bytes ke follow-up. Test frontend memakai IPC sintetis untuk opt-in, disclosure, approve/deny dan penolakan respons usang; test ACL sumber bukan pengganti WebView terpasang.

Lihat hasil aktual di [rencana produksi](rencana-coding-agent-produksi.md). Smoke aplikasi terpasang serta provider/key nyata tetap diperlukan. Jangan menandai seluruh coding agent atau tool provider native selesai berdasarkan implementasi ini.

## Proposal perubahan produksi — tahap 3a (review-only)

Setelah mencentang opsi read, tersedia opsi kedua **Minta usulan perubahan untuk review saja — tidak menulis file**. Keduanya default mati dan kembali mati setelah percobaan Send. Persetujuan baca tetap diwajibkan; kartu approval dari backend juga memperingatkan bahwa salinan asli dan usulan akan tersimpan sebagai teks di riwayat lokal.

Jalur native menggunakan `start_turn(requestProjectRead=true, requestChangeReview=true)`. Flag review tanpa read ditolak; tidak dapat digabung dengan lampiran file proyek yang sudah direview lewat jalur Send lama. Sesi/proyek/capability dan consent yang sama tetap berlaku. Tidak ada command IPC tulis baru.

Sesudah read disetujui, respons kedua model harus berupa JSON dengan tepat `before` dan `after`, maksimum 8.192 byte. `before` wajib nonkosong, cocok persis dan hanya muncul satu kali pada snapshot asli; `after` wajib berbeda dan lolos batas karakter/ukuran. Model tidak boleh memilih path/root atau menambahkan field lain. Respons biasa/markdown yang tidak mengikuti format menghasilkan kegagalan aman, bukan klaim proposal sukses.

Backend membangun hasil perubahan dalam memori, membaca ulang **file yang sama** (tetap maksimum 16 KiB), lalu menolak hasil bila snapshot berubah selama model membuat proposal. Tidak ada read file lain. Setelah validasi, backend menghasilkan perbandingan seluruh file berprefiks `-` untuk asli dan `+` untuk usulan, disertai path JSON-quoted, penanda newline akhir, dan label **Tidak ada file yang diubah**. Ini perbandingan review, **bukan patch Git/unified diff yang siap dieksekusi**. UI menampilkannya sebagai jawaban turn biasa; tidak mempercayai patch/path yang diberikan model dan tidak menulis file.

Respons proposal dibuffer sebelum ditampilkan; JSON mentah tidak dialirkan sebagai proposal parsial. Histori menyimpan teks perbandingan seperti jawaban chat lain, termasuk salinan isi file asli. Snapshot/generasi dapat berubah setelah pemeriksaan: hasil ini hanya bukti review atas snapshot saat itu, bukan jaminan file masih identik selamanya.

**Apply belum tersedia.** Objek proposal backend bersifat sementara selama pembentukan jawaban; teks dalam history bukan token persetujuan, bukan proposal backend yang dapat diajukan kembali, dan bukan wewenang menulis. Implementasi Apply berikutnya membutuhkan penyimpanan/binding proposal backend, review/consent terpisah, revalidasi drift dan mekanisme tulis aman lintas OS. Tidak boleh menambahkan tombol yang mengeksekusi teks diff ini langsung.
