# TRULEK

> **Integrasi terbaru:** panel Activity sekarang memakai IPC dan riwayat metadata operasi yang dicatat backend ke SQLite, bukan log buatan React. Ini menggantikan keterangan Activity “window-only” pada checkpoint R22 di bawah. Implementasi Rust terbaru masih menunggu compile/test native. [Matriks integrasi dan batas yang belum tersambung](docs/frontend-backend-integration.md).

> **Current R22 combined homepage batch:** interactive native PTY/ConPTY terminals, text-only live chat wiring, UTF-8 attachments, read-only Git Changes, isolated explicit app/static previews and window-only Activity. Feature source `50ba0b8` passed [Windows/Linux CI48609603077](https://github.com/wah-anggaaa/trulek-agent/actions/runs/48609603077) all five jobs, including actual PTY/ConPTY regression tests, audit and locked packages. Real provider/installed-app smoke is not passed. Automatic AI command tools/approvals and file editing remain unfinished. See [current scope, security boundaries and evidence](docs/backend.md#r22-current--combined-homepage-tools-automated-checks-verified). [Draft PR5](https://github.com/wah-anggaaa/trulek-agent/pull/5) stays open; **no merge without explicit user approval**, no release/deploy.

**Dibangun dengan tujuan. Dinamai sebagai pengingat.**

A local-first, open-source desktop coding workspace for Windows and Linux, built with **Tauri 2, Rust, React, TypeScript, Vite and SQLite**.

> **CI naming:** `windows-2022` is the GitHub Actions build/test runner (Windows Server 2022), **not** the app's minimum Windows version or the only target. The intended Windows clients are Windows 10/11 with WebView2. Installer smoke tests on real Windows 10/11 are still pending, so compatibility is not yet certified.

> **Historical Provider & Model checkpoint (R20; activation descriptions superseded by R22).** PR3 is merged as `a7a5c5c`; its final [CI48573879763](https://github.com/wah-anggaaa/trulek-agent/actions/runs/48573879763) passed all five jobs. R20 adds Anthropic (Claude), Google Gemini, OpenRouter, xAI, Groq, Mistral and a public-HTTPS OpenAI-compatible Custom provider beside OpenAI/DeepSeek. Windows desktop supports explicit saved-key catalog fetch only, with native Claude/Gemini authentication and bounded pagination. Custom API keys are isolated by the canonical full Base URL; DNS answers are checked and pinned, redirects/proxies disabled. This does **not** enable inference: DisabledTransport/inference-key denial and Linux/preview network gates remain. Feature source `60c1369` passed [CI48578424199](https://github.com/wah-anggaaa/trulek-agent/actions/runs/48578424199) ALL5, including native tests/lifecycle, strict Clippy, dependency audit and Windows NSIS/Linux DEB+AppImage packages. [PR4](https://github.com/wah-anggaaa/trulek-agent/pull/4) records final exact-head checks and merge audit. No real-provider or installed-app/manual smoke is claimed; that gate is mandatory before release. No release/deploy.

TRULEK's name remembers the Javan lapwing (_Vanellus macropterus_). No conservation-status claim is made here pending verification of a current authoritative source. The bird silhouette was supplied by the project owner in `trulek-logo/trulek-bird-mark.svg`; its geometry is preserved, with palette-adapted color and app-icon framing. No reference product assets are shipped.

## This slice

- Reference-aligned chat shell in Indonesian and English: preserved palette and headerless center navigation, empty timeline and a bottom floating composer with a project/context strip. Independent icon-anchored expand/collapse panels open from the bottom-left (projects) and bottom-right (context); both reserve layout space and support pointer/keyboard resizing. Continuous 440ms ease-out transitions reverse from the current pose on a second click, with no paper distortion. Composer and panel bottoms share one baseline; borderless icon controls sit flush in open-panel footers, with icon-only controls whenever either panel is open. Panel rows/actions have no nested card styling, and the footer/language regions have no internal divider borders. Settings floats above the chat without layout reflow, with a working persisted language preference and keyboard/outside-click dismissal. TRULEK branding lives inside the left sidebar; its bottom row keeps only the collapse control, with no language picker, duplicate Settings shortcut or duplicate folder action. Settings is accessed from the center navigation. Language selection is available only inside the floating Settings dialog; no top-right controls or boxed header. Draft text lives only in React memory (lost on reload); attachments are explicitly selected and sent with the message; native text sending requires saved provider/key/session metadata. Terminal is a separate explicit native shell lane, never an AI tool. The model control opens provider settings; saving alone does not test the connection. New or existing zero-message sessions leave the timeline completely blank, with no history heading or placeholder. Actual history, loading and safe errors remain visible when relevant. No fake agent responses or fabricated session history.
- Workspace reader, keyboard-operable controls, Escape/focus restoration and reduced-motion support. Both panels start folded; explicit folder activation opens Files. Changes/Preview/Activity now consume the native/read-only or window-local implementations described in R22; the web fixture never pretends to run native operations.
- Native commands for folder selection, recent projects, relative directory browsing, bounded UTF-8 reading, and language preferences; transactional SQLite schema v3 (workspace metadata plus local chat sessions/turns).
- Sectioned floating Settings (General, Provider & Model, Connection & Security, About) includes section search, validated preset/model save/clear with readback, dirty-edit preservation and local backend status. Native metadata persists through the existing Coordinator/SQLite commands; the explicit sample preview is memory-only. Metadata saved does **not** mean credentials, a model ID or network connectivity were verified. API-key save/delete requires Windows/Linux desktop secure device storage. Web preview remains unavailable. Fetch models uses only a saved key, returns validated model IDs, and never marks chat/tools as verified.
- Session creation/list/history now consume the existing native IPC commands. Sessions are explicitly read-only when created from this UI and scoped to the active project or genuinely projectless sessions. Lists/history page incrementally, ignore stale scope/selection results and render stored turns as plain text. At most 250 session rows and 200 turns / 2 MiB history text are displayed. Unsent draft text is not persisted or sent by creating/switching a session.
- Windows/Linux credential management is wired through narrow native provider commands and Settings: masked uncontrolled input, explicit scoped deletion confirmation, bounded ASCII validation, zeroizing Rust-owned secret buffers and no secret readback. Successful save/delete means storage acknowledgment only, not verified key/model/network. Catalog/inference reads stay backend-only; no secret is returned to the renderer. No app-managed SQLite/browser fallback; framework/JS/native copies and allocation/latency guarantees remain limited. Linux service availability/lock/prompt failures surface as safe codes; see R22 limits.
- Turn lifecycle UI uses the native ticket contract: a single in-flight renderer admission, 64 KiB input/256 KiB streamed output limits, ordered plain-text deltas, scoped Stop requests, persisted-result reconciliation and result acknowledgment. A failed/lost IPC response never automatically resends the prompt. Bounded pending-ticket discovery can resume monitoring after renderer reload. Session changes preserve the next draft and never display another session's output. Opt-in read mode now lets the model request up to four relative project files (16 KiB each, 32 KiB total) behind one explicit approval of the complete path list; no read occurs before consent. OpenAI-compatible, Anthropic, and Gemini adapters now use one bounded native read_file tool call with a provider-native approved tool result. This grants no edits or command execution. Tested through injected IPC, not live provider access; the development preview still cannot fabricate chat responses.
- The bounded text runner, real OS credential and fixed-origin HTTP/SSE adapters are implemented in the backend. Cooperative owned restart recovery, scoped vault revocation, bounded event transport and panic acknowledgment have Windows/Linux CI coverage. Native handlers are registered behind a narrow local-main ACL. The explicit model-catalog path reuses the fixed HTTP worker pool, a 15-second deadline, one catalog admission per coordinator, bounded response/IDs and safe errors. Production now selects the text transport and OS-store reads; actual network/model readiness remains unverified. See [backend checkpoint and limits](docs/backend.md).
- Reader/Changes and model text output cannot mutate project files. User-started native terminals have host permissions. **No automatic AI shell/write-file tools, login, or plugins yet**; the opt-in read-only tool is approval-gated.
- App-local data only; no telemetry, runtime font CDN, cloud account, remote backend, or auto-updater.
- The reader renders files as plain text. The separate explicit static Preview renders sandboxed, scriptless HTML only. Binary/non-UTF-8 files, links/reparse points, oversized files and out-of-root paths are rejected by the native implementation, **with automated platform tests; manual desktop smoke validation remains outstanding**.

See [progress and outstanding gates](docs/progress.md), [architecture decision](docs/adr/0001-foundation.md), [manual acceptance checklist](docs/acceptance.md), and [third-party notices](THIRD_PARTY_NOTICES.md).

## Panduan pengembangan dan data

- [Validasi lokal dan prasyarat terkini](docs/development.md)
- [Backup, pemulihan, dan penghapusan data](docs/data-recovery.md)
- [Smoke aplikasi desktop terpasang — belum dijalankan](docs/desktop-smoke.md)
- [Rencana peningkatan dan status pengerjaan](docs/rencana-peningkatan.md)

Listing direktori kini mengirim metadata truncation/skipped-entry dan menampilkan peringatan saat pemindaian 2.000 entri tidak lengkap; filter hanya mencari entri yang dimuat. Implementasi backend baru masih menunggu validasi Rust/native.

Daftar sesi menggunakan jendela maksimal 250 baris; muat berikutnya untuk menjangkau sesi lama dan refresh untuk kembali ke awal. Riwayat menggunakan jendela 200 turn / 2 MiB yang dapat bergeser tanpa menghapus data tersimpan.

## Frontend development

Requires Node 22.12+ (CI uses 22.22.3) and npm.

```sh
npm ci
npm run dev
```

Vite binds `0.0.0.0:1420` and accepts Arena `.e2b.app` preview hosts. Without Tauri it clearly reports that native access is unavailable. There is no browser-facing localhost API/backend server.

For an **explicitly labelled, in-memory sample workspace**, run:

```sh
# Linux shell
VITE_ENABLE_PREVIEW_FIXTURES=1 npm run dev
# PowerShell
$env:VITE_ENABLE_PREVIEW_FIXTURES='1'; npm run dev
```

This fixture is development-only and does **not** read your device, persist to SQLite, or prove the desktop integration works. Reloading the page resets the in-memory sample. It is excluded from `npm run build`; the production browser has no fake native fallback. Do not use a network-exposed dev server with real secrets.

### Interactive file-chat mock

With the sample fixture enabled, open `/?demo=file-chat` (or also set
`VITE_PREVIEW_FILE_CHAT=1` to open the mock at `/`). Open **loka-site (contoh)**,
select `README.md`, click **Tanya tentang file ini**, then open navigation and
select **Demo README** before pressing **Kirim**. The scripted reply streams in chunks and is
labelled as a simulation. Stop keeps partial output in session history until
you reload the preview. In **Demo README**, send a question without an
attachment to try the simulated read approval, or send `/diff Ubah judul
README.md` to review a scripted patch after approval. Denying the read does
not produce a patch. **Terapkan di simulasi** applies it only to this page's
in-memory README after checking that the original content still matches.
**Cek file contoh** verifies the new title without launching a shell. A page
reload restores the original sample. There are no provider requests, API keys, device
files or persistent history involved. This exercises the UI flow, not Tauri
or live inference.

## Desktop development (not yet validated here)

Install the [official Tauri prerequisites](https://github.com/tauri-apps/tauri-docs/blob/v2/src/content/docs/start/prerequisites.mdx), including Rust and Windows C++ tools/WebView2 or Linux WebKitGTK development libraries. `rust-toolchain.toml` pins the toolchain; the selected Tauri version requires Rust 1.92+.

```sh
npm ci
npm run tauri -- dev
```

SQLite lives in the OS app data directory for `app.trulek.desktop` as `trulek.sqlite3` (typically `%APPDATA%` on Windows or `$XDG_DATA_HOME` / `~/.local/share` on Linux). It stores project IDs/names/canonical paths, recency, language and plaintext session/turn text (including partial output). It does not automatically ingest workspace file contents or store provider credentials; user-entered chat can still contain sensitive content. It is not an encrypted vault. Native errors never return raw OS diagnostics to React. No automatic destructive migrations/reset. Workspaces are not copied into the app.

`src-tauri/Cargo.lock` is genuine, hash-verified, committed and structurally reviewed. CI fetch/test/Clippy/deny/package steps are locked-only; no bootstrap resolution remains. Full native artifact notices and distribution compliance still require review. Schema 3 upgrades versions 0/1/2 transactionally; malformed legacy state/error-code pairs fail closed without reset or silent repair.

```sh
cargo test --manifest-path src-tauri/Cargo.toml --no-default-features --locked
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
# On the matching platform, not cross-platform proof:
npm run tauri -- build --bundles nsis -- --locked
npm run tauri -- build --bundles deb,appimage -- --locked
```

These installer formats are **targets for validation, not verified release formats**. No macOS target, release workflow, release upload or signing configuration is included in this slice. Native compilation and packaging have passed in GitHub CI; build success does not prove installation, launch, native dialog interaction or accessibility.

## CI-first development in this sandbox

The user selected CI-first work while official Rust download hosts are unreachable
from the local sandbox. Cargo is a development prerequisite,not a late product
stage;local Rust is still **not installed**. Windows/Linux CI remains the actual
compiler/test evidence. CI now caches bounded registry/build outputs and the
exact-version audit tool,with OS/image/compiler/lock/lane isolation;all tests,
Clippy,advisory/license checks,locked packaging and lockfile guards still run.
No credentials/config/advisory database/user data or final bundle is cached.
Cold/warm verification and current results are tracked on draft PR2;do not assume
a cache hit or guaranteed speedup. See backend.md for cache boundaries and setup
evidence. No provider/send/secret integration is enabled by this workflow change.

## Backend2 adapters (R22 text-only activation; historical foundation limits)

Backend-only adapters now implement Windows Credential Manager and Linux Secret
Service (DH-encrypted session),plus fixed-origin HTTPS chat-completions streaming.
R22 registers text-only transport in desktop startup; explicit Send is required. There is
no environment/file/SQLite key fallback. Owned Secret buffers zeroize on drop;
that is not a guarantee about every HTTP/DBus/OS copy or protected process memory.
Linux Secret Service currently bounds returned keys after upstream DBus decoding;
strict preallocation bounds are not guaranteed (see current R22 limits).

HTTP uses system certificate verification,no proxy/redirect/automatic retry or
auto-decompression,deadline/cancel polling,context/output/event/wire limits,and
requires a protocol-specific completion marker rather than treating EOF as success. Real loopback mock HTTP
and ephemeral native-store CI tests are separate from manual installed-app smoke.
Test-only loopback injection is not exposed in production. Caller deadlines/drop
now use a fixed4-worker pool and bounded4-frame channel,not caller-owned runtime
teardown. A stuck OS DNS/TLS call retains its slot;no replacement-worker storm or
unbounded queue. This is not forced OS termination or immediate wire abort;app
shutdown/drain and real platform fault coverage remain gates.

`ChatRuntime::open_owned` takes a cooperative exclusive OS sidecar lock BEFORE
migration/recovery;legacy `open` holds a shared lock without recovery. Turn and
transport Control clones retain the lock through actual exit,even after runtime
Drop;shutdown closes admission and requests cancellation without joining. Only
trusted local app-data paths are supported,not hostile sidecar replacement,
hardlink aliases,network filesystems or bypassing raw SQLite writers. Desktop
startup now acquires this ownership BEFORE any app Storage connection. Unix
app-owned data-directory permissions are tightened to0700;final symlink/reparse/
non-directory rejected. Windows inherited ACL/ancestor/local-FS policy and actual
installed-app behavior still require review.

Replace/delete through the SAME vault revoke prior leases and already-built HTTP
transports before the native attempt,including failed/uncertain writes. The app-owned
coordinator serializes config/key mutations,revokes epoch+cancels before mutation,
and blocks admission after failure until a subsequent explicit successful mutation.
A shared shutdown token also revokes detached completed-turn Controls without
waiting for the management/native-operation mutex. This is NOT global
cross-vault/external revocation,an atomic config/key transaction,forced wire abort
or memory erasure of upstream copies. Fresh resolve reads actual native state.
Worker panic acknowledgment/targeted cleanup is tested;panic-hook redaction,
abort/double-panic containment and live native IPC/platform smoke remain open.
Native event delivery is pull-based:4tickets including completed-unacknowledged,
64frames/ticket,32events/poll,explicit ID-scoped acknowledgment after actual worker
result. No per-turn forwarding threads or unbounded webview push queue. Overflow
requests cancellation;history/result is authoritative,not missing terminal events.
Production start stays provider_unavailable;no secret/URL/activation IPC exists. See [backend](docs/backend.md),[acceptance](docs/acceptance.md)
and draft PR2 for exact latest-head evidence and remaining release gates.

## Checks

```sh
npm run format:check
npm run lint
npm run typecheck
npm run test -- --run
npm run test:backend:sql # Python 3 standard library; production SQL, not Rust execution
npm run licenses
npm audit --audit-level=high
npm run build
npx playwright install --with-deps chromium
npm run test:e2e
```

Playwright tests use synthetic fixtures and check navigation, keyboard dialog/cancel, file filtering, localized errors, WCAG A/AA axe checks and absence of non-local runtime requests. They are **not** native E2E tests. Use `CHROMIUM_EXECUTABLE_PATH` for an existing browser. `EVIDENCE_DIR=artifacts/screenshots` optionally saves UI screenshots; screenshots/traces/builds and staging Drive files are ignored by Git. No automatic Drive uploader is part of the product.

`npm run licenses -- --write` regenerates the reviewed lockfile inventory and runtime notice bundle; inspect the changes before accepting them. Unknown license expressions fail closed. This is not a complete legal/security audit. See the native/license limitations in the notices.

## Security boundary

No project writes or process execution are exposed in this slice. Future TRULEK shell/plugin operations deliberately run on the user's host, **not** in an OS sandbox; access modes are application policy, not OS isolation. Directory capabilities protect the app-mediated reader, not malicious third-party code or all hostile filesystem races/hard links. Third-party content can never grant new application permissions.

## License

Original TRULEK code: [MIT](LICENSE). The owner-supplied bird artwork has no separate license declaration supplied with the SVG; do not infer an MIT grant for it. Dependencies and fonts retain their own licenses and notices. No proprietary reference screenshots/assets are distributed.
