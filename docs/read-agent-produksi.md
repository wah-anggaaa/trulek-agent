# Read agent produksi — hingga empat file dengan persetujuan

Status: implementasi opt-in tersedia di jalur native; verifikasi CI dan provider nyata dilaporkan terpisah. Ini bukan demo Apply/Check dan tidak memberi izin tulis atau command.

## Cara memakai

1. Buka proyek dan pilih/buat sesi proyek dengan mode read-only.
2. Konfigurasikan provider/model serta key melalui Pengaturan. Chat biasa tetap text-only secara default.
3. Centang **Izinkan AI meminta baca hingga empat file proyek untuk tugas ini**, tulis tugas, lalu Kirim. Opsi kembali tidak tercentang setelah percobaan Send; tidak menjadi izin permanen. Mode proposal review tetap dibatasi ke satu file.
4. Backend mengirim tugas dan instruksi perencanaan ke provider. Jika model meminta file, kartu persetujuan menampilkan seluruh daftar path relatif. **File belum dibaca pada tahap ini.**
5. **Baca daftar file dan kirim ke provider** menyetujui seluruh daftar secara bersama: maksimal empat file, 16 KiB per file, 32 KiB total. Isinya dikirim ke provider yang telah dikonfigurasi, sebagai data tidak tepercaya, untuk menghasilkan jawaban. File sumber biasa juga dapat berisi rahasia: tinjau semua path dan kebijakan data provider sebelum menyetujui.
6. **Tolak baca** membatalkan turn. Stop juga membatalkan pekerjaan; timeout total termasuk waktu menunggu keputusan adalah 120 detik.

Jika model menjawab langsung, tidak ada file dibaca. Jika model tidak mematuhi format perencanaan, tidak ada fallback yang mengeksekusi teks bebas. JSON yang bukan permintaan `read_file` ditampilkan sebagai jawaban biasa; permintaan `read_file` yang invalid ditolak. Tidak ada directory listing atau pencarian otomatis; model harus menyebut setiap path yang diminta dan pengguna menyetujui daftar itu sebelum pembacaan. Edit multi-file, Check atau command belum tersedia. Apply satu-file hanya berjalan melalui consent UI/backend terpisah.

## Protokol dan batas

Adapter OpenAI-compatible (termasuk preset dan custom endpoint kompatibel), Anthropic Messages, dan Gemini kini menyertakan skema native `read_file`, mem-parsing satu tool call berbatas, lalu mengirim pasangan tool-call/tool-result sesuai protokol provider setelah approval. Backend tetap mengontrol path dan pembacaan. Parser menolak panggilan paralel, panggilan campuran teks/tool, refusal, argumen malformed, serta tool call tanpa izin. ID panggilan Gemini yang opsional dipertahankan bila ada; backend tidak mengarang ID untuk balasan. Fallback JSON berbasis teks hanya menjadi kompatibilitas provider sintetis/adapter yang tidak menawarkan native tool calling; tiga adapter produksi di atas memakai protokol native. Dukungan fitur dan kualitas output tetap bergantung pada model/provider nyata yang belum diuji. Semua adapter membatasi maksimal satu panggilan read per turn dan tidak menyediakan write/command.

Respons perencanaan dibuffer maksimum 8.192 byte UTF-8 dan tidak ditampilkan sebagai stream token. Jika daftar baca disetujui, respons kedua menggunakan stream jawaban biasa. Maksimum dua permintaan provider untuk satu tugas; keduanya memakai kontrol pembatalan/revokasi dan kebijakan origin/credential adapter yang sama. Tidak ada retry provider otomatis. Ini dapat menambah biaya satu request per tugas. Dukungan instruksi JSON dan kualitas jawaban model/provider nyata belum dibuktikan hanya dengan stub.

Prompt gabungan tetap dibatasi 65.536 byte, termasuk instruksi dan JSON file; input dekat batas dapat ditolak, bukan dipotong diam-diam. File dibaca setelah keputusan, bukan snapshot yang sudah dibuka sebelumnya di reader. Perubahan eksternal sebelum pembacaan bisa memengaruhi isi yang dikirim. Persetujuan ini adalah izin membaca path tersebut saat tindakan dijalankan, **bukan persetujuan diff atau izin menulis snapshot**.

## Batas keamanan backend

- Root berasal dari capability proyek aktif; sesi dimuat dari SQLite. Renderer/model tidak mengirim root ambient.
- `ReadTool` yang sama menegakkan daftar 1–4 path relatif unik, penolakan symlink/out-of-root, nama sensitif umum, UTF-8, maksimum 16 KiB per file/32 KiB total, deadline dan pembatalan. Daftar nama sensitif bukan detektor semua rahasia.
- Permintaan persetujuan memperoleh UUID backend. Keputusan harus cocok dengan request, turn dan sesi pending; konsumsi sender sekali pakai mencegah replay.
- Approve memeriksa generasi capability di bawah mutex Service yang sama dengan aktivasi proyek. Beralih proyek, termasuk kembali ke path semula, tidak mengesahkan request generasi lama. Pengguna masih dapat menolak/Stop request lama.
- Operasi yang sudah disetujui terhadap capability lama dapat selesai setelah perpindahan berikutnya; tidak dapat dialihkan ke root baru.
- Approval menunggu di worker runtime, bukan thread UI/async executor. Tidak memegang Service selama disk/provider I/O. Jumlah turn/ticket tetap dibatasi coordinator.
- IPC `decide_project_read` dilindungi permission khusus, hanya jendela `main`; tidak ada payload path atau byte file dari renderer pada keputusan.
- Tidak ada persetujuan permanen di database. Restart proses tidak menjalankan ulang permintaan, read, atau provider secara otomatis. Metadata ticket pending memungkinkan UI memuat ulang request yang masih hidup pada proses yang sama.
- Snapshot file dikirim hanya ke request lanjutan: sebagai native tool-result pada adapter OpenAI-compatible, Anthropic, dan Gemini atau data tak tepercaya pada fallback planner teks. Tool call/result tidak disimpan sebagai transkrip terstruktur di history lokal; teks tugas dan jawaban tetap mengikuti penyimpanan turn biasa. Ini bukan audit tool persisten atau jaminan penghapusan data di provider.

## Verifikasi

Test Rust mencakup workspace/SQLite sementara dengan provider sintetis untuk consent, scope, deny/Stop dan batas path; loopback HTTP menguji schema, parsing stream, dan pasangan native tool-call/tool-result OpenAI-compatible, Anthropic, dan Gemini. Frontend memakai IPC sintetis untuk opt-in, disclosure, approve/deny dan respons usang. Test Rust untuk perubahan terbaru belum dijalankan lokal karena toolchain tidak tersedia; CI/provider nyata serta WebView terpasang tetap menjadi gerbang.

Lihat hasil aktual di [rencana produksi](rencana-coding-agent-produksi.md). Smoke aplikasi terpasang serta provider/key nyata tetap diperlukan. Jangan menandai seluruh coding agent atau tool provider native selesai berdasarkan implementasi ini.

## Proposal perubahan produksi — tahap 3a (review-only)

Setelah mencentang opsi read, tersedia opsi kedua **Minta usulan perubahan untuk review saja — tidak menulis file**. Keduanya default mati dan kembali mati setelah percobaan Send. Persetujuan baca tetap diwajibkan; kartu approval dari backend juga memperingatkan bahwa salinan asli dan usulan akan tersimpan sebagai teks di riwayat lokal.

Jalur native menggunakan `start_turn(requestProjectRead=true, requestChangeReview=true)`. Flag review tanpa read ditolak; tidak dapat digabung dengan lampiran file proyek yang sudah direview lewat jalur Send lama. Sesi/proyek/capability dan consent yang sama tetap berlaku. Apply kini memiliki dua command IPC main-only terpisah dengan izin khusus; remote preview tidak diberi capability tersebut.

Sesudah read disetujui, respons kedua model harus berupa JSON dengan tepat `before` dan `after`, maksimum 8.192 byte. `before` wajib nonkosong, cocok persis dan hanya muncul satu kali pada snapshot asli; `after` wajib berbeda dan lolos batas karakter/ukuran. Model tidak boleh memilih path/root atau menambahkan field lain. Respons biasa/markdown yang tidak mengikuti format menghasilkan kegagalan aman, bukan klaim proposal sukses.

Backend membangun hasil perubahan dalam memori, membaca ulang **file yang sama** (tetap maksimum 16 KiB), lalu menolak hasil bila snapshot berubah selama model membuat proposal. Tidak ada read file lain. Setelah validasi, backend menghasilkan perbandingan seluruh file berprefiks `-` untuk asli dan `+` untuk usulan, disertai path JSON-quoted, penanda newline akhir, dan label **Tidak ada file yang diubah**. Ini perbandingan review, **bukan patch Git/unified diff yang siap dieksekusi**. UI menampilkannya sebagai jawaban turn biasa; tidak mempercayai patch/path yang diberikan model dan tidak menulis file.

Respons proposal dibuffer sebelum ditampilkan; JSON mentah tidak dialirkan sebagai proposal parsial. Histori menyimpan teks perbandingan seperti jawaban chat lain, termasuk salinan isi file asli. Snapshot/generasi dapat berubah setelah pemeriksaan: hasil ini hanya bukti review atas snapshot saat itu, bukan jaminan file masih identik selamanya.

**Apply kini tersedia sebagai alur satu-file eksperimental:** hanya proposal backend yang masih resident dan berstatus accepted, memerlukan preflight baca-saja, request izin pendek, lalu konfirmasi tulis kedua. Backend mengabaikan path/bytes renderer, memeriksa snapshot dan kandidat, menggunakan satu kali token backend serta memeriksa generasi proyek/shutdown sebelum publish. Windows memakai `ReplaceFileW`; Linux memakai sibling rename dan memulihkan permission bits biasa. Tidak ada apply dari teks history, tidak ada batch edit, command execution, atau operasi provider.

Batas penting sebelum rilis umum: tidak ada CAS terhadap proses eksternal yang memutasi parent path, belum ada journal/pemulihan crash/durable directory sync, dan ACL/xattr Unix belum dipertahankan. Pada Linux, Apply kini fail-closed jika target atau kandidat memiliki extended attributes (termasuk ACL yang terlihat melalui xattr); metadata tersebut belum disalin. Respons hilang setelah publish tetap memerlukan inspeksi manual. UI tidak pernah retry otomatis. Uji CI/build bukan installed smoke.

## Tahap 3b — keputusan review tersimpan (belum Apply)

- ✅ Proposal tervalidasi dipindahkan sekali dari worker ke cache backend hanya setelah
  turn `completed`, termasuk jika acknowledge dilakukan tanpa poll terminal.
- ✅ Cache process-local maksimal empat proposal, TTL lima menit sejak publikasi
  (poll/readback tidak memperpanjang TTL). Proposal tetap tersedia setelah acknowledge;
  eviction, expiry, atau restart tidak merekonstruksi proposal dari riwayat chat.
- ✅ Identitas proposal acak terikat session/turn/project dan generasi kapabilitas root.
  Accept hanya untuk generasi root yang sama; reject tetap bisa setelah pergantian project.
  Keputusan hanya sekali. IPC menerima ID dan boolean, bukan path/konten pengganti.
- ✅ Kartu produksi membaca proposal backend dan menyediakan terima/tolak terpisah dari
  demo Apply. Keputusan menunggu acknowledge; kegagalan balasan tidak dianggap sukses
  dan tidak dikirim ulang otomatis. Pengguna dapat membaca ulang status backend.
- ✅ Riwayat perbandingan dapat menawarkan pemeriksaan cache, tetapi teks riwayat bukan
  bukti keberadaan proposal atau otorisasi. Restart menampilkan proposal tidak tersedia.

**Batas keamanan:** accepted berarti keputusan review saja, **bukan izin Apply**.
Perintah review sendiri tidak menulis file; Apply memakai dua command main-only dan token
sekali pakai terpisah. Tidak ada eksekusi command atau token Apply persisten. Generasi root
yang sama juga bukan bukti snapshot file masih sama; executor Apply memeriksa ulang snapshot.
Cache menyimpan salinan data file di memori sampai TTL/eviction/drop; riwayat perbandingan
lokal mengikuti disclosure tahap 3a.

Validasi lokal slice ini: ✅ 119 Vitest, 34 pemeriksaan Python/ACL, enam pengujian
check-runner, lint/typecheck/format/build, serta 46 browser E2E. Pengujian kartu memakai
bridge injeksi; bukan bukti provider nyata atau desktop terpasang. Tes Rust baru mencakup
scoping, TTL/eviction, keputusan sekali, survive acknowledge, dan file tidak berubah;
hasil native Windows/Linux harus dilihat pada CI commit kode terkait.

✅ CI **48722984264** pada commit kode **66a2652** selesai sukses untuk keenam job:
frontend, Rust headless Linux/Windows, recovery runner Windows, serta native
Linux/Windows (termasuk Clippy dan paket DEB/AppImage/NSIS). Hasil ini bukan bukti
smoke aplikasi terpasang atau request provider nyata.

## Prasyarat safe Apply — preflight snapshot (belum menulis)

✅ Ditambahkan `preflight_change_review` dengan permission `change-preflight` main-only.
Renderer hanya mengirim ID session/turn/proposal. Backend mensyaratkan proposal diterima,
masih resident/belum TTL, dan root capability yang sama. Path dan snapshot berasal dari
proposal backend, bukan dari renderer atau teks history.

✅ Tombol **Periksa ulang snapshot (baca saja)** hanya tersedia untuk proposal accepted;
operasi harus diminta eksplisit. Ia membaca ulang maksimal 16 KiB menggunakan batas
workspace yang ada, menolak path terlindungi/symlink, file hilang/non-file/biner/oversize,
dan membandingkan **seluruh** snapshot, bukan hanya substring yang hendak diganti.
Tidak ada request provider baru. Balasan hanya berisi ID/path serta jumlah byte asal dan
usulan, tanpa salinan penuh file maupun token otorisasi.

✅ I/O berjalan di filesystem worker yang sudah dibatasi, tanpa memegang lock Service
atau cache review. Backend memeriksa ulang TTL/residency dan shutdown setelah I/O;
desktop memeriksa ulang generasi root sebelum mengembalikan hasil. UI memvalidasi
metadata balasan dan menghapus indikator sukses sebelumnya ketika pemeriksaan berikutnya
atau readback dimulai. Hasil terlambat dari kartu yang sudah dilepas tidak mengubah kartu baru.

**Penting:** hasil sukses hanya observasi pada saat file dibaca, bukan CAS, reservasi,
izin Apply, atau jaminan file tidak berubah sesudahnya. TTL dan pergantian root tetap dapat
terjadi setelah respons. Preflight ini sendiri tidak menulis dan tidak menciptakan izin.
Apply yang terpisah memeriksa ulang snapshot saat staging/publish. Preflight boleh diulang
eksplisit; tidak memperpanjang TTL proposal, mengubah keputusan accepted, atau menciptakan
izin Apply.

Validasi lokal: ✅ 124 Vitest, 35 Python/ACL, enam check-runner, format/lint/typecheck/build,
dan 46 browser regression. Tes kartu/IPC menggunakan bridge injeksi (bukan installed smoke).
Tes Rust baru meliputi accepted-only/scoping/root-generation/expiry/eviction, drift di luar
substring, file hilang/biner/oversize/directory, symlink swap di Unix, dan file tidak berubah.

✅ CI **48724717569** pada commit kode **cc88164**: keenam job sukses, mencakup
frontend, headless Rust Linux/Windows, Windows recovery runner, native tests/Clippy
Linux/Windows, serta paket DEB/AppImage/NSIS. Ini bukan installed/provider smoke.

## Fondasi penulisan — staging kandidat tanpa commit/IPC

✅ `ReviewProposal::stage_candidate` membuat kandidat sibling dari snapshot/usulan backend
tervalidasi. `StagedReplacement::publish_guarded` dipanggil hanya dari executor Apply
backend setelah consent terpisah; path dan bytes tidak datang dari renderer. Review/preflight
tetap read-only dan tidak memanggil publish.

Primitive ini:

- Membatasi input/hasil 16 KiB, memeriksa kembali path terlindungi serta snapshot penuh.
- Memegang capability direktori induk yang dibuka komponen-per-komponen tanpa mengikuti
  symlink; menolak symlink/reparse yang terdeteksi sebelum membuka komponen.
- Membuat `.trulek-candidate-<UUID>.tmp` sibling dengan `create_new`/no-follow, tanpa
  menimpa file yang sudah ada. File kandidat tetap bermode `0600` di Unix; Windows mewarisi
  ACL parent. Ini bukan jaminan kerahasiaan pada parent dengan ACL yang terlalu luas.
- Menulis seluruh kandidat dan `sync_all` sebelum mengembalikan handle non-serializable,
  kemudian membaca ulang snapshot untuk mendeteksi edit biasa selama staging.
- Pada Linux, menolak target atau kandidat dengan xattr apa pun saat staging dan tepat sebelum
  publish. Ini melindungi ACL/security labels/user metadata yang belum disalin, tetapi bukan CAS;
  xattr yang ditambahkan oleh proses eksternal setelah pemeriksaan terakhir tetap di luar jaminan.
- Menghapus kandidat pada discard eksplisit (error cleanup dilaporkan), Drop, partial write,
  kegagalan write/sync yang dikembalikan, atau unwind. Drop/cleanup pada error bersifat
  **best-effort**; bukan jaminan penghapusan, secure erase, atau recovery setelah crash.

Batas yang belum diselesaikan: file kandidat dapat tertinggal bila proses crash/abort atau
cleanup gagal. Belum ada auto-scan/delete startup (jangan menghapus file berdasarkan pola
nama saja). Nama acak dan handle parent bukan isolasi terhadap proses lain yang dapat
memutasi direktori induk; pemeriksaan ulang snapshot sebelum `publish` bukan CAS dan penulis
lain masih dapat berlomba antara pemeriksaan dan rename. Pada Unix, identitas device/inode
target diperiksa untuk mendeteksi penggantian inode yang terjadi lebih awal; ini tidak menutup
race terakhir. Byte kandidat juga diperiksa ulang sebelum rename. `publish` berarti rename
berhasil terlihat, bukan bukti directory-entry crash durability; error sekitar operasi
filesystem belum dipetakan ke recovery journal/hasil tidak pasti. Pada Unix publish mensyaratkan UID/GID kandidat dan target sama, lalu mengembalikan bit
permission biasa setelah rename; bit khusus setuid/setgid tidak dipertahankan. ACL POSIX,
xattr dan timestamps belum dipertahankan; setelah crash di antara rename dan chmod hasil
mungkin sudah terpasang dengan mode privat `0600`. Windows memakai `ReplaceFileW` untuk meminta OS mempertahankan ACL/
security descriptor target; CI memeriksa konten dan attributes dasar, bukan ACL custom atau
race terhadap penggantian parent path. Target/kandidat dibaca ulang lewat directory
capability, tetapi publikasi Windows tetap memakai absolute path canonical yang dapat
berlomba dengan mutasi parent oleh proses eksternal. Hardlink target terputus dari inode
lama setelah rename, bukan dimutasi in-place. Primitive ini **tidak boleh dihubungkan ke Apply
produksi** sebelum kontrak konkurensi lintas proses, metadata, hasil tidak pasti, recovery
dan uji power-loss memenuhi persyaratan.

✅ Pengujian ditambahkan untuk kandidat valid, discard/Drop, mode Unix, partial write dan
error injeksi, unwind, error cleanup eksplisit, drift sebelum/selama staging, input invalid/
oversize, hardlink tidak berubah, symlink leaf/parent Unix, serta integrasi proposal backend
termasuk penolakan nama terlindungi. Ini bukti primitive pada direktori sementara, bukan
bukti safe Apply, pengujian power-loss/disk-full nyata, atau aplikasi terpasang.

✅ Validasi kode staging **35c9151**: lokal `check:frontend` lulus (124 Vitest,
35 Python/ACL, enam check-runner, format/lint/typecheck/build). CI **48727660066**
seluruh enam job sukses: frontend termasuk browser regression, Rust headless Linux/Windows,
Windows recovery runner, serta native Linux/Windows tests/Clippy/audit dan bundles
DEB/AppImage/NSIS. Bukan installed/provider smoke atau pembuktian commit/write produksi.

## Fondasi izin Apply terpisah — internal, belum IPC/commit

✅ Backend `ReviewStore` kini menyediakan lifecycle request/decision terpisah dari
`ReviewStatus::Accepted`. Maksimal satu request Apply per proposal resident, UUID baru,
terikat session/turn/proposal serta capability root. Request berulang yang masih pending
mengembalikan ID sama tanpa memperpanjang masa berlaku. Masa berlaku maksimal 60 detik,
tidak melewati TTL proposal. Denial, keputusan berhasil, atau request kedaluwarsa tidak
dapat diterbitkan ulang untuk proposal yang sama; diperlukan proposal/review baru.

✅ Approval menghasilkan `AuthorizedCandidate`, capability in-memory non-Clone dan
non-Serialize yang hanya dapat dikonstruksi oleh backend. Ia memegang proposal/snapshot
asli, bukan konten/path request renderer. Menerima review atau preflight tidak dapat
membangun capability ini. Denial tetap dapat dikonsumsi setelah perpindahan root; approval
hanya untuk generasi capability root yang cocok.

✅ Capability dikonsumsi sebelum operasi staging, termasuk jika staging gagal atau hasil
hilang. `stage(self, ...)` memeriksa waktu/residensi/root, membaca ulang snapshot penuh lewat
primitive staging yang ada, lalu memeriksa waktu/residensi lagi. Eviction, prune expiry atau
drop ReviewStore mencabut capability yang sudah dilepas dari cache. Bila izin habis setelah
staging, kandidat di-Drop (cleanup best-effort), bukan diteruskan sebagai sukses.

✅ Lifecycle ini kini terhubung ke coordinator, bounded filesystem worker dan dua command
IPC berizin main-only: request izin lalu keputusan tulis terpisah. Sebelum publish, worker
memeriksa residensi/TTL proposal, root capability, generasi aktivasi proyek dan shutdown lewat
atomic guard tanpa menahan Service lock selama I/O. UI menuntut preflight dan konfirmasi kedua;
response hilang tidak diulang otomatis.

Primitive `publish_guarded` tetap bukan CAS terhadap process lain, bukan jaminan durability,
ACL/xattr preservation penuh atau recovery. Build/CI tidak membuktikan installed smoke.

✅ Tes ditambahkan untuk request hanya setelah accepted, ID scoping, approval terpisah,
replay/denial, TTL pendek/tidak diperpanjang, TTL proposal, root-generation change, drift
file, eviction/drop store, dan cleanup bila expiry terjadi selama staging. Pengujian memakai
clock terkontrol dan workspace sintetis; bukan UI consent atau installed/provider smoke.
