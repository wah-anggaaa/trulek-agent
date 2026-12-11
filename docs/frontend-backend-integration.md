# Status integrasi frontend → backend

Diperbarui: 10 Desember 2026. “Terhubung secara kode” tidak sama dengan lulus native end-to-end. Cargo tidak tersedia di sandbox lokal. CI run `48712931222` pada commit `ead1fe5` telah meluluskan enam job: frontend, backend Rust Windows/Linux, Windows portable, dan native Windows/Linux. Ini mencakup test, Clippy dan paket NSIS/DEB/AppImage, bukan smoke aplikasi terpasang atau provider nyata.

## Activity — implementasi koneksi selesai ✅, verifikasi native tertunda

Alur produksi sekarang:

`ActivityPanel → WorkspaceBridge.getActivity/clearActivity → Tauri get_activity/clear_activity → Storage → SQLite preferences[activity.history]`

- Proxy React yang sebelumnya membuat log berdasarkan panggilan bridge dihapus. Frontend tidak lagi menciptakan riwayat native atau mengirim event log buatan sendiri.
- Backend mencatat operasi dari enum tertutup: pickWorkspace, activateRecent, listDirectory, readText, setLocale, createSession, startTurn, stopTurn, terminalStart, terminalClose, projectChanges, openProjectPreview, setShellPreferences.
- Maksimal 100 entri terbaru, snapshot JSON dibatasi 32 KiB dan divalidasi kembali saat dibaca. Setiap entri hanya UUID event, waktu epoch milidetik, operasi tetap, dan boolean hasil. Tidak ada argumen, path, pesan, perintah shell, hasil file, API key, atau diagnostik OS.
- Data tersimpan di SQLite yang sama tanpa migrasi skema, sehingga desainnya bertahan setelah renderer/aplikasi dibuka kembali. Test persistence Rust telah dieksekusi melalui CI; test SQL juga membuktikan query read/upsert/clear bertahan setelah database dibuka ulang. Verifikasi melalui UI aplikasi terpasang tetap tertunda.
- Read/clear Activity dilindungi permission `activity-history`, hanya untuk jendela `main`. Tidak ada command IPC append/log bebas. Preview remote tidak diberi capability ini.
- Operasi polling, input/resize terminal, pengelolaan key, dan pembacaan history tidak dicatat. Ini bukan transkrip terminal atau daftar lengkap seluruh IPC.
- Pencatatan best-effort: kegagalan menyimpan log tidak mengubah hasil operasi utama atau memicu replay. Karena itu riwayat ini **bukan audit keamanan yang dijamin lengkap**. Penulisan log bisa menambah latensi operasi SQLite.
- Clear menghapus hanya key `activity.history`. Gagal clear tidak menghapus daftar lokal secara optimistis. Clear sukses diikuti readback; operasi lain yang berjalan bersamaan bisa menghasilkan entri baru setelah clear.
- Tidak ada polling Activity otomatis; pembukaan tab dan tombol muat ulang mengambil data terbaru. Request usang setelah bridge berubah/panel ditutup diabaikan.
- Preview browser contoh mengembalikan daftar kosong dengan label eksplisit, bukan mengaku membaca perangkat.

### Bukti lokal

- ✅ 95 test Vitest, termasuk enam test panel Activity dan kontrak IPC tanpa payload log.
- ✅ 28 test SQL/recovery/ACL, termasuk query Activity produksi dan main-only permission.
- ✅ Tiga test runner Node, format, lint, typecheck, production build.
- ✅ 43 test browser E2E dijalankan ulang; stub IPC homepage kini menyediakan get/clear Activity dari state backend sintetis.
- ✅ Test Rust untuk batas 100, persistence/reopen, clear yang menjaga preferensi lain, serta data rusak telah melewati CI Windows/Linux. Formatting/parsing WASM sendiri tetap bukan typecheck.
- ⏳ Aplikasi desktop terpasang Windows/Linux, credential store dan provider nyata belum diuji pada batch ini.

## Penguatan frontend saat verifikasi tahap 1 ✅

Pemulihan proyek terakhir mempertahankan konteks hasil aktivasi native meskipun listing awal gagal, sehingga tersedia retry direktori tanpa aktivasi ulang. UI tidak melanjutkan listing setelah unmount ketika aktivasi baru selesai. Preview mereset status/port per proyek dan tidak memublikasikan respons lama ke proyek baru; command native yang telah dikirim tidak diklaim dibatalkan dan tidak diulang otomatis.

Tujuh regression test baru lulus; total lokal **102 Vitest, 32 Python, enam test runner**, format/lint/typecheck/build dan **43 browser E2E**. Test renderer ini menggunakan bridge sintetis, bukan bukti jendela native. Detail status bertahap ada di [rencana produksi](rencana-coding-agent-produksi.md).

## Read agent hingga empat file — implementasi produksi opt-in

Jalur native menghubungkan opsi per-tugas → coordinator → adapter provider → `ReadTool` → kartu approval → `decide_project_read` main-only → pembacaan capability → request jawaban. Adapter OpenAI-compatible, Anthropic Messages, dan Gemini memakai native function/tool calling beserta tool-result sesuai protokol setelah approval; fallback planner JSON berbasis teks hanya dipakai adapter yang tidak memiliki native tool interface. Maksimum empat file (16 KiB/file, 32 KiB total) dengan satu UUID consent untuk daftar lengkap, kecocokan ticket/session, dan revalidasi generasi proyek. Default chat tetap text-only. CI/provider nyata belum diverifikasi untuk perubahan ini; lihat [cara pakai dan batas](read-agent-produksi.md).

## Proposal/review produksi — tahap 3a, tanpa Apply

Mode review opt-in memanggil jalur read/approval yang sama, lalu backend memvalidasi JSON literal `before`/`after` model melalui `ReviewProposal` dan menolak drift file sebelum membentuk perbandingan asli/usulan. Jawaban history tetap **bukan token Apply**. Apply memakai request dan token sekali pakai backend terpisah; tidak menggunakan patch/history renderer. Lihat [batas Apply](read-agent-produksi.md#proposal-perubahan-produksi--tahap-3a-review-only).

## Matriks koneksi lainnya

| Area                           | Koneksi kode                                                           | Verifikasi/batas                                                                                           |
| ------------------------------ | ---------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| Workspace/file reader          | IPC ke capability workspace Rust                                       | Listing berbatas; test Rust CI lulus, smoke UI tertunda                                                    |
| Sesi/riwayat/bahasa            | IPC ke SQLite                                                          | Unit/SQL lulus; bukan bukti WebView native                                                                 |
| Provider/key/catalog           | Handler dan OS-store backend tersedia                                  | Tidak ada uji key/provider nyata baru                                                                      |
| Chat/stream/Stop               | Coordinator/ticket backend tersedia                                    | Browser memakai stub; provider nyata belum diverifikasi                                                    |
| Terminal                       | IPC PTY/ConPTY tersedia                                                | Test Rust CI lulus; input native bukan sandbox; smoke UI tertunda                                          |
| Git Changes                    | Inspeksi Git backend read-only                                         | Tidak melakukan stage/commit/write                                                                         |
| Preview aplikasi               | Membuka jendela preview tanpa main IPC                                 | Dev server masih dijalankan sendiri melalui terminal                                                       |
| Static HTML preview            | Render scriptless sandboxed lokal                                      | Sengaja bukan browser aplikasi penuh; aset relatif belum dimuat                                            |
| Activity                       | ✅ UI → IPC → backend-recorded SQLite                                  | Native end-to-end masih tertunda                                                                           |
| Review perubahan produksi      | Opt-in, backend memvalidasi snapshot/proposal                          | Review-only; tidak menulis file atau menyediakan Apply                                                     |
| Demo read approval/apply/check | Hanya fixture                                                          | **Belum terhubung ke operasi produksi**                                                                    |
| Tool model baca/tulis/command  | Read hingga empat file opt-in; tulis multi-file/command belum produksi | Native OpenAI-compatible, Anthropic, Gemini; fallback teks hanya untuk adapter tanpa native tool interface |
| Lifecycle dev server otomatis  | Belum terimplementasi                                                  | Tidak ada deteksi/eksekusi script proyek otomatis                                                          |

## Pekerjaan yang masih diperlukan untuk tool produksi

1. Proposal harus dibuat backend dan terikat turn, sesi, project capability, dan snapshot file; renderer/model tidak boleh memilih root ambient.
2. Persetujuan harus sekali pakai dan spesifik terhadap tindakan yang ditampilkan; perubahan file setelah review wajib membatalkan apply. Demo diff bukan proposal produksi.
3. Apply perlu penggantian file yang aman terhadap symlink/race, perlindungan file sensitif, batas ukuran, dan penanganan kegagalan parsial yang dapat diuji di Windows/Linux.
4. Command/check membutuhkan executable/dialect tervalidasi, konfirmasi hak host, pembatasan output/deadline, kill/process ownership, serta larangan replay setelah hasil tidak pasti.
5. Tool call native `read_file` diterima pada OpenAI-compatible, Anthropic, dan Gemini hanya saat read-agent opt-in aktif; tool write dan command tetap tertutup. Uji cancellation/recovery provider nyata tetap menjadi gerbang.
6. Dev-server lifecycle otomatis perlu pemilihan perintah eksplisit, ownership proses, dan penutupan server; jangan menjalankan package scripts dari proyek tanpa persetujuan.

Tidak ada klaim seluruh frontend telah terhubung ke backend nyata. Activity dan read-agent multi-file opt-in terhubung secara kode; edit multi-file dan command AI tetap belum diaktifkan.

### Proposal tersimpan — keputusan review tanpa Apply

✅ Produksi: `get_change_review` dan `decide_change_review` terhubung melalui ACL main-only.
Backend menerbitkan proposal hanya setelah turn selesai, sekali per pending turn;
acknowledge tidak menghapus cache proposal. Cache maksimal empat entri/lima menit,
process-local, tanpa rekonstruksi dari history. Accept/reject sekali terikat ID session,
turn, proposal dan generasi project-root untuk acceptance. UI menunggu acknowledge,
menolak metadata lintas turn, tidak optimistis setelah kegagalan decision, dan menyediakan
readback eksplisit. Ini bukan kontrak penulisan/Apply; kedua command tidak menerima path
atau konten dari renderer. Pengujian UI/IPC injeksi bukan smoke desktop/provider nyata.

### Preflight snapshot proposal (read-only, bukan Apply)

✅ `preflight_change_review` / `WorkspaceBridge.preflightChangeReview` terhubung main-only
melalui permission terpisah. Input hanya sessionId/turnId/proposalId; hasil terikat identitas
proposal dengan jumlah byte snapshot dan usulan. Tombol tampil setelah accepted dan tidak
memanggil provider. Batas baca 16 KiB; backend memeriksa snapshot penuh dan kapabilitas root,
TTL/residency sesudah I/O, lalu desktop memeriksa ulang generasi aktivasi. UI menolak hasil
lintas proposal dan tidak menampilkan sukses jika backend menolak drift. Hasil tidak disimpan
sebagai token Apply dan tidak mengaktifkan penulisan. Tes UI/IPC injeksi bukan installed smoke.

### Kandidat tulis backend — sengaja belum terhubung

### Apply satu-file — terhubung, belum general-release-ready

✅ UI native mewajibkan review accepted, preflight, request izin, lalu konfirmasi Apply kedua.
Backend membatasi izin satu kali/TTL, memvalidasi seluruh metadata request dengan ticket,
memakai snapshot/path proposal dari cache backend, dan mengerjakan I/O di bounded worker.
Activation generation dan shutdown dicek tanpa memegang Service lock saat I/O.

✅ Windows menggunakan `ReplaceFileW`; Linux memakai sibling rename dan mempertahankan mode
permission biasa. Test UI/IPC menguji consent terpisah dan tidak replay saat hasil tidak pasti.
Remote preview tidak memiliki permission Apply.

Batas belum tuntas: external-process/parent-path race, ACL/xattr Unix, hasil post-rename yang
hilang, directory durability/crash journal dan installed smoke. Fitur memerlukan inspeksi
manual bila balasan Apply hilang; jangan retry. Tidak diklaim safe Apply menyeluruh atau rilis.
