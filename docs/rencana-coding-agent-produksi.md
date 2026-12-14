# Rencana pengerjaan coding agent produksi

Status: **alur Apply satu-file kini terhubung di native UI/IPC untuk Windows dan Linux: review → preflight → request izin → konfirmasi kedua → bounded worker. Rilis umum tetap diblokir oleh race parent/external writer, ACL/xattr Unix, recovery crash/uncertain response dan installed smoke.**

## Prioritas lanjutan yang diminta

Pekerjaan berikutnya dikerjakan bertahap dengan urutan: (2) native tool calling provider, (3) penguatan Apply yang aman, (4) runner Check/command dengan approval, lalu (5) lifecycle dev-server/preview. Urutan ini menjaga perubahan izin backend tetap dapat diaudit dan dites per irisan; satu fitur tidak dianggap selesai hanya karena desain/dokumentasinya ada. Semua gerbang Windows/Linux, regresi Rust, dan smoke aplikasi/provider tetap wajib sebelum klaim siap rilis.

Catatan ini menindaklanjuti permintaan pengguna untuk mencatat fitur yang belum berfungsi penuh atau belum terhubung ke backend produksi. CI hijau tidak berarti seluruh fitur coding agent sudah selesai. Setiap pekerjaan hanya ditandai selesai ✅ setelah lingkup dan bukti pengujiannya jelas.

## Sasaran

Alur produksi yang dituju: pilih proyek → kirim tugas ke provider → AI meminta membaca file → pengguna menyetujui → backend membaca file yang diizinkan → AI mengusulkan perubahan → pengguna meninjau diff dan menyetujui Apply → backend menerapkan perubahan dengan aman → pengguna menyetujui Check/command → hasil nyata ditampilkan → preview dijalankan melalui proses yang dimiliki aplikasi.

Demo/fixture tidak boleh dianggap implementasi alur tersebut. Flag demo tidak boleh dijadikan izin operasi proyek nyata.

## Kemajuan tahap 1

- ✅ CI baseline commit `ead1fe5`, run `48712931222`, seluruh enam job lulus. Ini bukti test/build CI, bukan bukti alur aplikasi terpasang.
- ✅ `npm run smoke:prepare` membuat workspace sintetis dan template bukti per eksekusi tanpa menyentuh profil pengguna, menjalankan installer, script proyek atau provider.
- ✅ Fixture mencakup Unicode, file kosong, binary/UTF-8 invalid, canary luar workspace dan link bila OS mengizinkan; semua status bukti awal `not_run`.
- ✅ Tiga regression test generator ditambahkan ke runner Node lokal dan job Windows portable. Dokumentasi integrasi diperbarui agar hasil CI Rust tidak lagi disebut belum dieksekusi.
- ⏳ Sandbox ini tidak menyediakan Cargo maupun lingkungan desktop Windows/Linux terpasang. Uji UI native, provider nyata dan credential store tetap membutuhkan akun OS/VM sementara; tidak ditandai lulus berdasarkan generator.
- ⏳ Belum ada izin tool model baru yang diaktifkan; read/approval produksi adalah tahap berikutnya setelah gerbang terkait diperiksa.

### Perbaikan alur workspace dan preview — selesai dalam lingkup frontend ✅

- ✅ Startup: setelah `activateRecent` berhasil, proyek aktif dan scope sesi dipasang sebelum listing. Jika listing gagal, error tetap ditampilkan dan pengguna dapat memuat ulang direktori tanpa memilih folder lagi. Aktivasi yang gagal tidak diperlakukan sebagai proyek aktif.
- ✅ Startup yang dibatalkan karena komponen ditutup tidak melanjutkan permintaan baca direktori setelah aktivasi yang terlambat selesai.
- ✅ UI preview dipisahkan per identitas proyek: status sukses/error/busy dan port direset saat proyek berubah, termasuk A → B → A. Respons lama tidak menimpa status request proyek baru atau memicu replay.
- Batas preview: request native lama mungkin tetap membuka jendela untuk proyek asal. Pergantian state UI **bukan pembatalan command native**, tidak menutup jendela/proses lama, dan tidak menambahkan lifecycle server otomatis.
- ✅ Tujuh regression test ditambahkan (tiga startup, empat preview). Bug listing dan status preview direproduksi gagal sebelum perbaikan; test lulus setelah perbaikan.
- ✅ `check:frontend` lokal: **102 Vitest, 32 Python, enam test runner**, format/lint/typecheck/build. Seluruh **43 browser E2E** lulus di Chromium 158.
- ⏳ Test memakai bridge sintetis; belum merupakan bukti installed-app/IPC native atau provider nyata. Gerbang tahap 1 di bawah tetap terbuka. Tidak ada tool edit/command produksi yang diaktifkan.

## Fokus produksi: read/approval hingga empat file

- ✅ Jalur produksi opt-in: polling request backend, kartu disclosure, IPC keputusan main-only dan pembacaan capability. OpenAI-compatible, Anthropic, dan Gemini kini memakai native `read_file` tool call dan tool-result sesuai protokol; regression Rust untuk perluasan protokol ditambahkan tetapi belum dijalankan lokal.
- ✅ Sesi/proyek diambil backend; satu consent UUID terikat ticket/sesi dan daftar path lengkap, sekali pakai serta terikat generasi capability. Batas empat file, 16 KiB per file/32 KiB total; tanpa tulis/command dan tanpa retry provider otomatis.
- ✅ Test frontend/IPC opt-in, keputusan sekali pakai dan UI approve/deny lulus secara lokal; test SQL/ACL sumber juga lulus. Test Rust baru lulus pada kedua job backend headless Windows/Linux di run `48715858225` (commit `f16e16e`), termasuk Clippy. Native UI/provider nyata tetap belum diverifikasi.
- ✅ Pengujian lokal terbaru: 107 Vitest, 33 Python/ACL dan enam test runner lulus. Dua browser test baru memverifikasi approve/deny melalui adapter native dengan IPC sintetis; enam test browser area homepage/read lulus setelah perbaikan selector styling.
- ⏳ Run awal gagal pada empat assertion browser karena class status privasi lama dipakai label opt-in; label kini memiliki class sendiri tanpa melonggarkan assertion. Satu test native Linux lama juga mengandalkan close descriptor mentah; fixture kini melakukan unlock eksplisit seperti ownership produksi agar fork test paralel tidak menahan lock. Validasi ulang penuh masih diperlukan.
- ⏳ Native tool calling kini diimplementasikan untuk adapter OpenAI-compatible, Anthropic Messages, dan Gemini SSE. Perluasan tersebut belum dikompilasi/dites Rust pada lingkungan ini; provider/model nyata belum diverifikasi. Tahap 2 masih menunggu gerbang verifikasi tersebut.
- ⏳ File yang disetujui dapat berisi rahasia meskipun namanya tidak termasuk daftar sensitif; disclosure menyebut pengiriman ke provider. Snapshot baca tidak menjadi transkrip tool persisten.
- ⏳ Safe Apply, Check/command, dan dev-server otomatis masih pekerjaan berikutnya.

Cara pakai, protokol, biaya request tambahan, batas input/deadline dan risiko: [read agent produksi](read-agent-produksi.md).

## Posisi tahap saat ini

| Tahap                    | Status aktual                                                                                                                                                                                                 |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1 — verifikasi koneksi   | Persiapan dan perbaikan frontend selesai pada lingkupnya; smoke aplikasi terpasang tetap terbuka.                                                                                                             |
| 2 — read/approval        | Read/approval opt-in tersedia; adapter OpenAI-compatible, Anthropic, dan Gemini memiliki native read_file call. Rust untuk perubahan terbaru dan provider nyata belum diverifikasi.                           |
| 3 — review/Apply         | **Review dan Apply satu-file tersedia sebagai slice eksperimental.** Apply memiliki dua konfirmasi dan jalur native Windows/Linux; race, recovery, metadata dan installed smoke masih menghalangi rilis umum. |
| 4 — Check/command        | Belum diimplementasikan secara produksi.                                                                                                                                                                      |
| 5 — dev-server lifecycle | Belum diimplementasikan; preview manual yang ada bukan lifecycle otomatis.                                                                                                                                    |
| 6 — end-to-end terpasang | Belum dijalankan.                                                                                                                                                                                             |

### Tahap 3a — proposal/review produksi (tanpa tulis)

- ✅ Opsi review per tugas ditambahkan; membutuhkan opsi read dan persetujuan file dari backend. Opsi baca biasa tetap bekerja tanpa mode review.
- ✅ Respons model dibatasi JSON `before`/`after` 8 KiB, tanpa path/root tambahan. Backend memakai `ReviewProposal`, memastikan literal cocok unik, perubahan valid dan hasil maksimal 16 KiB.
- ✅ File yang disetujui dibaca ulang untuk menolak drift selama model menyusun proposal. Perbandingan dibuat backend dari snapshot asli dan hasil terhitung, bukan patch renderer/model yang dieksekusi.
- ✅ Disclosure menyatakan perbandingan/asli tersimpan dalam history lokal dan tidak memberi izin Apply/command. Output menyatakan file tidak diubah.
- ✅ Validasi lokal sebelumnya: **109 Vitest, 33 Python, enam test runner**, format/lint/typecheck/build; **46 browser E2E** termasuk tiga kasus read/approval/review melalui IPC sintetis. Setelah irisan multi-file, validasi terbaru `npm run check:frontend` lulus dengan **130 Vitest, 35 Python, enam test runner**, format/lint/typecheck/build. Rust belum dijalankan lokal karena toolchain tidak tersedia.
- ✅ Tiga test Rust review baru lulus pada job backend Windows/Linux di run `48719020204`, commit `17f3c2c`, bersama Clippy. Cakupan: proposal valid tanpa tulis, output invalid/drift/overflow tanpa tulis, serta larangan sukses review tanpa file disetujui. Seluruh enam job run tersebut lulus: frontend, kedua backend Rust, Windows portable, serta native Windows/Linux (test, Clippy, audit dan paket NSIS/DEB/AppImage). Ini bukan smoke aplikasi terpasang/provider nyata.
- ✅ Apply eksperimental kini menggunakan proposal/cache backend, consent terpisah dan executor lintas Windows/Linux; teks review di history **tidak dapat dipakai sebagai token**. Batas keselamatan/recovery dan rilis umum belum selesai (lihat slice Apply di bawah).

## Daftar pekerjaan dan urutan

### 1. Verifikasi koneksi yang sudah tersedia

- [ ] Uji aplikasi terpasang Windows dan Linux pada profil/proyek sementara: buka workspace, daftar/baca file, sesi/riwayat/bahasa, Activity dan persistence setelah restart.
- [ ] Verifikasi provider dan credential store OS: simpan/hapus key, kirim chat nyata, streaming, Stop, error dan pemulihan tanpa replay. Jangan menyimpan key dalam log atau bukti.
- [ ] Verifikasi PTY/ConPTY melalui UI, termasuk resize, output, kegagalan input parsial, tutup/buka tab dan penutupan proses. Terminal bukan sandbox keamanan.
- [ ] Verifikasi Git Changes read-only dan isolasi preview dari IPC jendela utama.

**Selesai bila:** tersedia bukti native per OS sesuai `desktop-smoke.md`, bukan hanya hasil stub browser atau paket berhasil dibangun. Perbaiki kegagalan nyata yang ditemukan sebelum memperluas otomatisasi.

### 2. Tool AI membaca proyek dengan persetujuan

- [ ] Hubungkan protokol tool provider ke coordinator backend dan UI approval produksi; jangan mempercayai instruksi dalam isi file.
- [ ] Ikat permintaan ke turn, sesi, capability proyek, path tervalidasi dan batas ukuran. Model/renderer tidak boleh menentukan root ambient.
- [ ] Persetujuan sekali pakai, spesifik terhadap file/aksi yang ditampilkan, dengan penolakan dan pembatalan yang eksplisit.
- [ ] Tangani perpindahan proyek, Stop, restart, request usang dan error tanpa menjalankan ulang tindakan otomatis.

**Selesai bila:** proyek sementara benar-benar dibaca hanya setelah persetujuan yang cocok; penolakan, traversal/symlink, file sensitif, proyek berubah dan pembatalan diuji.

### 3. Proposal perubahan, review diff dan Apply produksi

- [ ] Buat proposal di backend, terikat snapshot file, proyek, sesi dan turn; tampilkan diff nyata sebelum persetujuan.
- [ ] Implementasikan apply sekali pakai dengan revalidasi snapshot dan penulisan aman terhadap symlink/race, batas ukuran serta perlindungan file sensitif.
- [ ] Tolak apply bila isi/path/proyek berubah setelah review; tangani kegagalan parsial tanpa klaim sukses palsu atau replay.
- [ ] Ganti alur demo dengan IPC produksi yang terbatas, tanpa mengizinkan renderer menulis path sewenang-wenang.

**Selesai bila:** file proyek sementara berubah tepat sesuai diff yang disetujui; penolakan, persetujuan berulang/usang, drift, race dan kegagalan tulis diuji di Windows/Linux.

### 4. Check dan command produksi

- [ ] Tampilkan executable, argumen, direktori kerja dan risiko hak host sebelum persetujuan pengguna.
- [ ] Validasi executable/dialect dan ikat izin sekali pakai ke tindakan yang disetujui. Jangan mengeksekusi teks model atau script proyek secara otomatis.
- [ ] Batasi output, durasi dan jumlah proses; sediakan Stop/cancellation serta ownership proses dan turunannya.
- [ ] Tampilkan stdout/stderr, exit code dan hasil tidak pasti secara jujur; jangan mengulang command setelah timeout/error yang tidak membuktikan proses belum berjalan.

**Selesai bila:** pemeriksaan nyata berjalan hanya setelah persetujuan; output/exit code akurat dan skenario gagal, timeout, Stop serta cleanup proses diuji lintas OS. Pembatasan ini bukan klaim sandbox OS.

### 5. Lifecycle dev server dan preview

- [ ] Pengguna memilih/menyetujui perintah server dan direktori proyek; jangan otomatis menjalankan package scripts dari proyek tidak tepercaya.
- [ ] Kelola proses, status startup, alamat/port, kegagalan dan Stop; tentukan cleanup saat proyek/jendela/aplikasi ditutup.
- [ ] Hubungkan preview ke server yang benar tanpa memberi konten preview akses main IPC.
- [ ] Putuskan dan dokumentasikan dukungan aset relatif preview HTML statis melalui mekanisme lokal terbatas ke capability proyek; jangan membuka akses filesystem ambient.

**Selesai bila:** start → ready/error → preview → stop bekerja dengan server nyata, tidak meninggalkan proses yatim dan tetap mengisolasi konten proyek.

### 6. Gerbang end-to-end dan pelaporan status

- [ ] Uji alur lengkap baca → review → apply → check → preview pada proyek sementara di Windows/Linux.
- [ ] Pertahankan regression test frontend, Rust, SQL/ACL dan browser; bedakan fixture, test native dan uji provider nyata dalam laporan.
- [ ] Perbarui matriks integrasi dan checklist dengan hasil aktual, batas verifikasi serta bukti per OS. Jangan menandai seluruh fitur selesai berdasarkan CI saja.

## Batas pekerjaan dan status berikutnya

✅ Daftar pekerjaan, urutan, batas keamanan dan kriteria selesai telah dicatat.

⏳ Checkbox native dan gerbang end-to-end tetap terbuka. Sambil mengumpulkan bukti paket/provider nyata, fokus kode berikutnya adalah lifecycle proposal backend dan desain Apply aman; command/dev-server otomatis tidak boleh dianggap selesai atau diaktifkan melalui flag demo.

Referensi: [matriks integrasi](frontend-backend-integration.md), [rencana peningkatan fondasi](rencana-peningkatan.md), [gerbang smoke desktop](desktop-smoke.md).

### Pembaruan 3b: penyimpanan proposal dan keputusan review

✅ Diimplementasikan: proposal backend process-local yang bounded/TTL, publikasi sekali
setelah turn sukses, tetap tersedia setelah acknowledge, main-only IPC lookup/decision,
serta kartu produksi terima/tolak sekali dengan readback setelah balasan tidak pasti.
Accepted **bukan Apply** dan tidak menulis file. Lihat `read-agent-produksi.md`.

✅ Pemeriksaan lokal: 119 Vitest, 34 Python/ACL, enam check-runner, 46 browser,
format/lint/typecheck/build. Native/Rust divalidasi lewat CI; smoke installed/provider
nyata tetap terbuka. Bagian safe Apply tahap 3b belum selesai dan tidak ditandai selesai.

✅ CI lintas platform **48722984264** untuk kode **66a2652**: seluruh enam job sukses,
termasuk Rust headless, native tests/Clippy, dan paket Linux/Windows. Tidak menggantikan
smoke installed/provider nyata.

### Prasyarat berikutnya: preflight snapshot read-only

✅ Diimplementasikan: pemeriksaan ulang eksplisit proposal accepted, snapshot penuh,
scoping/TTL/root-generation sebelum dan sesudah I/O, worker filesystem terbatas, serta
kartu produksi yang menjelaskan hasilnya bukan izin Apply. Lokal: 124 Vitest, 35 Python/ACL,
enam runner dan 46 browser regression lulus, juga format/lint/typecheck/build.

**Safe Apply masih terbuka.** Preflight terpisah tidak menyelesaikan race antara pemeriksaan
dan rename. Slice penulisan harus menentukan threat model concurrent writer dan mempertahankan
izin Apply terpisah dari accepted/preflight; tidak boleh menyebut rename biasa sebagai CAS.
Sebelum mengaktifkan write: desain rooted parent handle/temp `create_new` dengan cleanup,
penolakan symlink/reparse/hardlink sesuai kebijakan, preservasi metadata yang didukung,
flush/durability dan error setelah commit yang tidak boleh dilaporkan sebagai pasti gagal,
serta pengujian Windows/Linux untuk drift/race/permission/disk failure dan recovery.
Bila platform tidak memenuhi kontrak keselamatan yang disepakati, write harus fail closed.

✅ CI **48724717569** untuk kode **cc88164**: seluruh enam job Windows/Linux sukses,
termasuk native tests/Clippy dan bundles. Installed/provider nyata belum diverifikasi.

### Apply satu-file — fitur terhubung, eksperimen native

✅ Jalur review accepted → preflight → izin Apply sekali → konfirmasi eksplisit kedua
terhubung melalui permission main-only, worker bounded, token backend non-serializable,
root-generation/shutdown fence, dan publish sibling satu file. UI tidak mengirim path atau
replacement bytes. Windows memakai `ReplaceFileW`; Linux memakai rename sibling dan
mengembalikan permission mode biasa. Regression UI/IPC/backend/native CI ditambahkan.

Sebelum general release: hilangkan/reduksi race path terhadap proses eksternal, preservasi
ACL/xattr/metadata Linux, durable journal/recovery serta readback hasil tidak pasti, uji
installer/ACL nyata pada Windows dan Linux. Jika jawaban Apply hilang, UI meminta inspeksi
manual dan tidak mengirim ulang. Lihat batas rinci pada `read-agent-produksi.md`.

⏳ Irisan penguatan yang sedang dikerjakan menolak Apply Linux bila target atau kandidat memiliki
extended attributes; regression test ditambahkan, tetapi compile/test Rust belum dijalankan
di lingkungan ini. Ini fail-closed, bukan dukungan preservasi metadata atau penghapusan race
external writer.

✅ Bukti slice staging: kode **35c9151**, CI **48727660066** seluruh enam job sukses
(termasuk Rust/native Windows/Linux, Clippy dan bundles). Lokal check:frontend lulus:
124 Vitest, 35 Python/ACL, enam runner, format/lint/typecheck/build. Browser regression
lulus pada job frontend CI. Safe Apply dan installed/provider smoke tetap terbuka.

### Fondasi izin Apply satu kali (internal)

✅ Lifecycle izin Apply backend terpisah dari accepted/preflight ditambahkan: satu request
per proposal, TTL maksimal 60 detik dibatasi TTL proposal, keputusan sekali, root-generation
binding, dan capability non-Clone/non-Serialize yang dikonsumsi sebelum staging. Eviction/
drop cache mencabut capability detached; error/drift/expiry tidak mengizinkan reissue.

UI/IPC kini memakainya untuk Apply satu file pada Windows/Linux. Integrasi utama tersedia,
tetapi parent-path/external-writer race, metadata Unix ACL/xattr, hasil tidak pasti dan
recovery crash masih menghalangi klaim safe/general-release Apply. Installed smoke tetap
belum dilakukan.

## Roadmap jangka panjang (setelah alur inti produksi)

Dipindahkan ke sini dari dokumen rencana induk lama di Drive (14 Des 2026) agar tidak hilang saat dokumentasi Drive dirapikan. Semua tahap berikut **belum dimulai** dan tetap butuh acceptance criteria rinci sebelum implementasi:

1. Edit/modes: tool tulis multi-file, mode Plan/Act, approval, diff review, cancel process-tree.
2. MCP: stdio + Streamable HTTP, OAuth, katalog, konfigurasi manual/impor.
3. Skills: `SKILL.md`, progressive disclosure, impor lokal/GitHub.
4. Plugin DSH/Cordis: host/runtime/services/lifecycle/distribusi.
5. Browser first-party: CDP, profil khusus, approval.
6. OpenCode SDK: runtime/auth/event/stop PoC Windows–Linux.
7. Git penuh: diff/tes proyek/preview otomatis (paralel setelah single-agent stabil).

Urutan ini dapat berubah atas keputusan pengguna; prioritas tetap pada [alur produksi di atas](#prioritas-lanjutan-yang-diminta).
