# Backend checkpoints B1–B2 — sessions, text turns and lifecycle

> **Pembaruan Activity:** UI → get/clear IPC → backend-recorded SQLite sudah diimplementasikan; keterangan window-only Activity pada checkpoint historis di bawah telah digantikan. Log best-effort tanpa argumen/rahasia, bukan audit lengkap. Rust/native belum diverifikasi pada batch terbaru. Lihat [status integrasi](frontend-backend-integration.md).

> Panduan operasional checkout saat ini: [development](development.md), [data recovery](data-recovery.md), dan [smoke native](desktop-smoke.md). Status perbaikan baru ada di [rencana peningkatan](rencana-peningkatan.md). Angka test/CI dan label “current” pada checkpoint di bawah berlaku untuk commit historis yang disebutkan, bukan hasil validasi perubahan baru.

## R22 current — combined homepage tools (automated checks verified)

This section supersedes older R21/R20 “current”, disabled-transport and settings-only descriptions below. The user's larger homepage batch is implemented together in frontend/backend; it is **not yet an all-features-complete coding agent**. PR5 remains draft; **no merge without explicit user authorization**, no release/deploy.

- User terminal: native Unix PTY / Windows ConPTY, xterm loaded on demand, up to 4 sessions, persistent environment/cwd, independent shell defaults or explicit new-session selection, resize, 1 MiB/session output ring, 32 KiB polls, 4 KiB writes. Explicit host-permission warning before starting. Switching projects/defaults does not move or kill an existing shell; the terminal displays its original cwd. Close/app exit terminates the owned process group/Windows Job Object. This is **not an OS sandbox**, and escaped Unix descendants are not guaranteed contained. Failed/partial input is not replayed; renderer stops subsequent queued input after error.
- Text chat: native startup explicitly selects `DesktopCredentialStore` + `LiveTextTransport` on Windows/Linux. Messages are sent only on Send, using saved configuration and OS key; no startup request or automatic file/shell/model-tool access. Existing ticket/Stop/recovery/revocation/output limits remain. OpenAI-compatible, Anthropic Messages and Gemini SSE protocols have native header/body/parsing paths; custom origins retain public HTTPS/DNS pinning, no proxy/redirect/retry. Catalog inclusion is not proof that every model supports this text protocol. Real provider credentials/network are not verified here.
- Keys: Windows Credential Manager / Linux Secret Service with bounded operations and no app-managed plaintext fallback/readback. A locked/unavailable service fails safely. Linux's key-size check is after upstream DBus decode, not a strict preallocation bound; library/HTTP/OS secret copies are not guaranteed zeroized. Legacy management-only/disabled test fixtures stay fail-closed and are not production selectors.
- Attachments: explicit browser/native file selection, UTF-8 text only, up to 4 files / 48 KiB total; binary, malformed UTF-8 and common credential filenames refused. This is **not secret-content detection**: users must review contents. Text/name are JSON-quoted as untrusted user data, included only on Send, and then stored with that session's message/history. Unsent attachments remain memory-only.
- Changes: explicit refresh of Git status + tracked diff vs HEAD (staged fallback for unborn HEAD), 1 MiB per subprocess / 5-second deadline, no shell, pager, optional index writes, fsmonitor, external diff/textconv, submodule execution or configured clean/process filters. Git is resolved via canonical absolute PATH entries outside the project, never a cwd/relative-PATH executable. All Git remote transports/lazy object fetching are denied, including repository-config overrides. No commit/stage/write UI. Requires Git and selected project root to be the Git top-level; safe errors otherwise.
- Preview: selected HTML uses sandboxed scriptless/formless `srcdoc` with restrictive CSP; no relative assets. Full apps use an explicitly started user-terminal dev server and explicit local port 1024–65535; opens a separate `project-preview-*` native window, **not** a privileged main iframe. Main-only capabilities do not match those windows; max4 open previews. This does not start/stop a server, grant AI tool access, prove a port belongs to that project, or certify third-party app content.
- Activity: bounded 100-entry window-only operation names/times/outcomes; no arguments, command strings, chat/attachment text, file output or keys. It is not a persistent audit transcript. Clear affects only this view.

Validation: frontend unit69 (10 files), typecheck/lint/build/format, SQL23, license inventory276 and npm audit0 pass locally. Full browser41 passes, including ID/EN at 900/1568px, attachment Send, Changes, static preview sandbox, explicit port/window IPC, Activity, terminal confirmation/input/resize/close and axe. Browser screenshots/IPC fixtures are not native/provider smoke.

Feature source `50ba0b8a11cf9d36403e76f72301fe6f0e640ee2` passed [CI48609603077](https://github.com/wah-anggaaa/trulek-agent/actions/runs/48609603077) **ALL5 SUCCESS**, watcher exit0, exact SHA and required native steps verified through the API: Windows/Linux headless + desktop Rust tests, real PTY/ConPTY state/resize/close/reader cleanup, protocol/header/body/split-UTF8/tool-rejection fixtures, Git-filter/transport/path regressions, main-only ACL, OS credential lifecycle, strict Clippy/fmt, advisory/license audit, lockfile guards and locked NSIS/DEB/AppImage packages/artifacts. No local Cargo/rustc is available; these are actual CI executions, not local native claims. Source audit fixed redirected parent stdio bypassing ConPTY, uncertain multi-chunk paste continuation, escaped-Unix-reader leaks, Git clean/process filter execution, project-local executable lookup and lazy-fetch/remote-helper exposure. Windows stdio behavior was cross-checked against WezTerm `pty/src/win/{pseudocon,procthreadattr}.rs` at `01821526971234923bc13a67bb3296556b56260f`; Raffia remains the per-command reference, not a PTY implementation.

Installed-app/manual provider smoke remains **mandatory before release**, not passed by screenshots/CI packages. The final documentation-head checks are tracked on [draft PR5](https://github.com/wah-anggaaa/trulek-agent/pull/5); source success above is not substituted for that exact head. No merge/release/deploy.

R22 screenshots uploaded to Drive `trulek-ss`, all visibly watermarked synthetic IPC: [Attachments + Changes ID](https://drive.google.com/file/d/1jYr-RUbA_jG1x3Cl_vfWSiBI3XWNixZJ/view) / [EN](https://drive.google.com/file/d/16yTOvImxxOcnI3MR5PhF1qMs0SaJ2qJ2/view); [Terminal ID](https://drive.google.com/file/d/1dyJRii3ZR6Grl_2vCp2OkoLhM-baWMeQ/view) / [EN](https://drive.google.com/file/d/1zywiMANbG63P_Zyh1PllN845lvx-fctJ/view). Actual Windows ConPTY, Unix PTY, credential-store and protocol regression results must be read separately from native CI; real provider and installed desktop smoke are not implied.

Unfinished: separate auditable AI per-command runner/approval UI, automatic model tools/file editing, automated dev-server lifecycle, relative assets for static previews, image/PDF attachments and a full installed Windows/Linux smoke. Do not mark the entire homepage/agent “selesai”. Existing shell AI defaults are stored but not yet consumed by an execution tool.

## R21 historical — manual shell settings before R22

User approved two lanes: interactive user PTY/ConPTY terminals, separate AI command runner following Raffia's per-command pattern, manual shell selection/settings, plus explicitly launched web-app/static project previews. **No merge without explicit user permission**; push/PR allowed. This supersedes earlier automatic-merge instructions.

This batch implements **settings only**, not the entire front-page request: `Terminal & Shell` in Settings, independent terminal/AI defaults, Auto/detected installed shells, manual absolute executable path + explicit dialect, native executable picker, rescan and SQLite persistence. Windows detects pwsh/Windows PowerShell/CMD/Git Bash; Unix detects Bash/Zsh/sh/pwsh. Missing explicit choices do not silently fall back. Detection excludes relative PATH entries; save validates bounded executable metadata, never executes a probe. A file passing metadata checks is NOT a verified working shell. Custom launch arguments are not supported yet. Defaults are intended for NEW sessions only; no process is currently launched, modified or stopped.

Reference inspected: `whyuangga/raffia-agent` at `db5851247c180053a6ae379c9b309184a93cde64` (MIT), `packages/agent/src/{shell.ts,shells.ts,server.ts}`, shell tests, desktop wrapper and source tree. Reference uses native-host per-command shell processes, shell-specific invocation, process-tree stop/timeout, bounded output and approvals; not evidence of an interactive PTY implementation. Independent TRULEK settings implementation; no upstream tests run/source copied. No OS sandbox/VM/container introduced.

Feature source `dbd02d20d598f82055eb03163f9e10db004ceb25` passed [CI48592618859](https://github.com/wah-anggaaa/trulek-agent/actions/runs/48592618859) **ALL5 SUCCESS**: exact SHA/job/required native steps API-verified + watcher exit0. Rust fmt/tests/strict Clippy, OS credential lifecycle, dependency audit, locked native packages NSIS/DEB/AppImage and artifacts pass on Windows/Linux. Cargo remains unavailable locally; these are actual CI executions, not local Rust claims. Local build/typecheck/lint/format, unit63, full browser37 (including ID/EN,900/1568px shell contracts + axe), SQL23, licenses274/audit0 pass. Source audit checked no-spawn behavior, absolute/manual path validation, relative-PATH exclusion, no silent fallback, atomic two-lane preference persistence/revalidation, metadata-only caveat, narrow main-window ACL, async single-flight/picker cancellation/errors and unchanged inference gates. No new dependencies. [Screenshot ID](https://drive.google.com/file/d/19wM5Z2hf0mLFB-K6u1hZj9uCUdiW78hZ/view) / [EN](https://drive.google.com/file/d/1VC7QQS1_sLh5PIZERJB80BeBgsy1wSLZ/view) uploaded to Drive `trulek-ss`, watermarked synthetic IPC, not shell execution/native smoke. [Draft PR5](https://github.com/wah-anggaaa/trulek-agent/pull/5) records final documentation-head validation; **not merged**. Interactive terminals/multiple live sessions, command runner/approval/child cleanup, live chat/attachments, Changes/Preview/Activity remain **unfinished**, not activated by settings. No release/deploy/merge.

## R20 historical — popular and custom provider configuration/catalogs verified

PR3 is MERGED (`a7a5c5c`, final source `82fa231`, CI48573879763 ALL5 SUCCESS).
This section supersedes older current/draft/policy headings below.

- Implemented metadata/UI/key targets for OpenAI, DeepSeek, Anthropic (Claude), Google Gemini, OpenRouter, xAI, Groq, Mistral and Custom (OpenAI-compatible only).
- Custom name/Base URL/model persist atomically in existing preferences; keys remain OS-only. Full canonical Base URL SHA-256 isolates custom keys, including different paths on one origin; changing URL never reuses another target's key. Rename/model changes keep the same key target.
- Windows catalog-only fetch: Bearer on compatible presets; Claude x-api-key + anthropic-version; Gemini x-goog-api-key and models/name normalization. Claude/Gemini opaque cursor pagination retains original host/path. Fail closed on malformed/repeating/oversized pages; max8 pages, 4096 rows, 8MiB aggregate, shared15s deadline/worker and revocation/shutdown guards. Catalog is not capability or API-key verification.
- Custom requires public HTTPS DNS hostname, no userinfo/query/fragment/IP/local host. Resolve all answers, reject private/reserved/mapped addresses, pin allowed IPs into reqwest; no proxy/redirect/retry. OS DNS resolution can occupy a bounded shared worker until the OS resolver returns; caller deadline still applies, not a hard DNS cancellation guarantee. LAN/Ollama, custom headers/auth and non-compatible protocols are not supported.
- Production DisabledTransport/inference-key denial remain; Linux management/network and browser-preview network remain unavailable. No inference/tools activation or real-provider tests.
- Local production build/typecheck/lint/format, unit59, SQL23 and full browser33 pass (ID/EN compact/desktop contracts + axe). Feature source `60c136984718ed3e7b177c2050d292a123a22a4e` passed [CI48578424199](https://github.com/wah-anggaaa/trulek-agent/actions/runs/48578424199) **ALL5 SUCCESS**, API exact-SHA/job/step verified plus watcher exit0. Includes Windows/Linux headless and native tests, OS credential lifecycle in isolated runners, strict Clippy, dependency audit, lock guards and Windows NSIS/Linux DEB+AppImage artifacts. New Rust tests cover registry/serialization, URL rejection, custom key isolation/revocation, metadata reload, native catalog schemas/headers, actual loopback cursor pagination and public IP filtering. Fixture-only TypeScript/Send-selector corrections retained all assertions. Earlier interrupted CI runs were superseded, not treated as passes.
- Four watermarked synthetic-IPC screenshots uploaded to Drive `trulek-ss`: [Claude ID](https://drive.google.com/file/d/1wsIirO-HYP23rgef89eRQ-UlgQ595GT4/view), [Claude EN](https://drive.google.com/file/d/1OCegOBKhQFZridP0iI7oyiwi3jLvmmIY/view), [Custom ID](https://drive.google.com/file/d/1ZwRA_7tqu1xxj-nEEzE4TjEEzoZCRnPP/view), [Custom EN](https://drive.google.com/file/d/1PajjshWYeaGKm5XfHYSgliR7iPDW-1R6/view). These are not installed-app/live-provider proof.
- Source audit checked legacy credential compatibility, custom namespace/canonicalization, native auth isolation, cursor host/path retention, DNS pinning, atomic metadata revalidation, input clearing, ACL/command scope, and unchanged inference/Linux/preview gates. npm licenses274/audit0 pass. [PR4](https://github.com/wah-anggaaa/trulek-agent/pull/4) is authoritative for final documentation-head CI and merge audit; feature-source success above is not substituted for those checks. Mandatory installed-app/manual/native smoke remains deferred to BEFORE RELEASE, not passed. No release/deploy.

> **Current R19 policy:** Windows saved-key reads are now allowed only for explicit fixed-origin model catalog requests. Inference reads and DisabledTransport remain closed; Linux stays gated. Older write/delete-only/no-network descriptions below are historical checkpoints.

Latest R17: desktop now uses ManagementCredentialStore + DisabledTransport.
Only Windows credential write/delete is enabled; reads and inference remain
unavailable everywhere. Linux management is disabled pending DBus/prompt review.
The older UnavailableCredentialStore/no-secret-IPC descriptions below are historical;
R17 at the end records the current narrow management boundary and limitations.

Date: 2026-12-09. The user explicitly requested backend-first work with mocks.
This advances a bounded part of stages 2–3 without claiming stage 1's native gate
has passed in full. **Rust tests/fmt/Clippy now pass in Linux/Windows CI.** Cargo.lock is committed and CI is locked-only; current verification is tracked on draft PR2;the earlier PR1 evidence below is historical. Source audit is complete with the integrity defect fixed by f069fbc. Post-fix CI48397203925 passed all5 at11e5bca. User explicitly authorized foundation merge after final green checks and deferred unperformed manual native smoke to a mandatory pre-release gate. No UI changes.

## Current Backend2 batch — owned desktop coordinator / bounded native polling

Source **5e271ddd2cb91f71bfe5ab2a5a1f0f43507dffa0 / CI48513368760 ALL5 SUCCESS**,
API exact-head/required native credential,Clippy,audit,package/artifact/lock steps
verified,watcher exit0.87chat integrations (14new coordinator tests),32HTTP/worker/
zeroize,4compile-fail doctests;startup path unit tests1Windows/2Linux added.
SQL23/frontend13/browser5 and full locked native Windows/Linux test/build/audit
lanes PASS. Rust evidence is remote CI,not local Cargo. Final docs-only head is
revalidated on PR2. Backend2 INCOMPLETE,PR2 OPEN DRAFT,no merge/release/deploy.

### Startup now owns before storage / recovery

Desktop initializes private app-data path,then Coordinator::open(open_owned),THEN
its workspace Storage connection. No app connection can migrate/recover before
cooperative lock acquisition. Initialization failure retains a safe code (including
busy for second instance),not fallback DB/reset. Single local main-window ACL only.
ExitRequested/Exit requests coordinator shutdown without joining providers.

Final app-data symlink/reparse/non-directory rejected. Unix creation uses0700,
existing app-owned directory tightened0700 after UID check. This is ONLY app-data,
never the user-selected workspace. Windows inherited app-data ACL,ancestor/local-FS
policy and adversarial filesystem races remain review gates. Cooperative sidecar
is not raw SQLite/hardlink/hostile replacement/network-FS protection. Actual
installed two-instance/restart/dialog behavior is NOT certified by CI packaging.

### One owner/config/key lifecycle coordinator

Coordinator privately holds runtime,vault,transport factory,management gate and
pending tickets. No renderer can inject a factory/store/path/endpoint/activation
flag. Config read/write/clear revalidate existing metadata;key mutation methods
remain trusted Rust ONLY,not native IPC accepting secret strings.

Management uses a separate try-lock from workspace Service;provider/native I/O
never holds the workspace-wide mutex. Before config/key mutation:mark blocked,
revoke epoch,cancel active controls,then revoke vault generations and attempt one
operation. Failure/uncertain write leaves admission blocked;status/reads do NOT
retry or unblock. Only a subsequent explicit successful mutation does. Config
writes retain existing transaction/rollback semantics;key deletion does not clear
metadata/history. This is NOT an atomic keychain+SQLite transaction.

Start gate checks closed/blocked/fixed backend policy and ticket quota BEFORE key
read/history insertion. Fresh validated config+lease resolved inside serialized
admission;factory build must be local/bounded,provider I/O stays on worker. Wrapped
provider/stream retains epoch+shared shutdown token with Control/file ownership.
Shutdown closes admission and revokes even detached completed-turn Controls without
management-mutex acquisition. Stop/poll/ack also bypass that native-operation gate;
SQLite/runtime mutex latency is not universally zero. Native blocked work may live
on;no forced wire abort,thread kill or complete upstream-copy scrubbing claim.

**Production is deliberately Coordinator<UnavailableCredentialStore,
DisabledTransport>.** Native start returns provider_unavailable BEFORE native key
read,user-input append or ticket allocation. Valid config is NOT readiness/live
permission. No environment/config/model switch enables real credentials/HTTP.
Separate vaults/external keychain/raw SQLite edits still bypass coordinator;this
is an app-mediated boundary,not a sandbox. Native key/preallocation/prompt-latency/
copy/secret-safe diagnostics gates remain before installing live adapters.

### Native command contract — polling,not forwarding threads

Build manifest,generated command registration,workspace.toml chat-turn-control
permission and main capability updated together for:

- provider_status:validated config+policy/blocked/closed/recovery/ticket counts,
  NOT keychain presence or credential readiness.
- set_provider_config/clear_provider_config:validated fixed preset+model metadata,
  no URL/key/secret;all mutations use coordinator revocation boundary.
- start_turn(sessionId,text):fixed backend120s budget,no caller timeout/provider/
  access escalation. Disabled production rejects as above.
- stop_turn(sessionId,turnId):ID-scoped cooperative stop,never reservation release.
- poll_turn(sessionId,turnId):at most32events and cached optional actual result.
- acknowledge_turn(sessionId,turnId):only after actual worker result;early ack busy,
  mismatch/stale ID not_found. Explicitly discards unread events on successful ack.

No frontend bridge/composer change or UI activation. No renderer key/URL/provider/
path/activation argument,remote origins,generic filesystem or tools permission.
Native commands run in spawn_blocking using an Arc coordinator,not the workspace
Service mutex and not the UI thread. Native handler compilation/ACL tests are NOT
Tauri invocation E2E or a manual installed-app pass.

At most4tickets INCLUDING completed-unacknowledged,64frames/ticket,32events/poll.
No per-turn forwarding threads/unbounded webview PUSH queue. Ordinary invoke
concurrency/framework JSON preallocation is not newly certified. Forgetting ack
exhausts quota/fails busy instead of silently recycling live work. Queue overflow/
disconnect requests cancel without blocking;persisted history/actual result remain
authoritative,terminal events may be lost. Result can accompany a partial event
batch;drain further or reload history before ack. Actual outcome cached until ack;
no false inference from terminal-event receipt/silence. Turn/transport Control
clones continue retaining OS ownership through actual exit/last clone drop.

### Tests and observed initial failure

14new real coordinator/runtime/SQLite tests inject synthetic store/factory ONLY:
disabled preflight(no key/input/ticket),owned recovery/cross-process exclusion,
ordered persisted events/cached outcome,4completed ticket cap,early/ID-scoped ack,
metadata/key cancellation+failed mutation blockade/no retry,atomic config rollback,
absent/corrupt metadata/key,bounded inputs,poll32/queue overflow,stop/shutdown while
native mutation blocked,detached epoch/shutdown/file lease,scoped key deletion,
static native manifest/ACL consistency.1Windows/2Linux native startup path tests
validate private path/non-directory and Unix symlink/permission behavior.

Initial4fc657d/CI48512418951:Linux/frontend PASS,both Windows FAIL one NEW overflow
fixture(expected cancelled,got failed;86/87pass). Available annotations omit exact
error category;do not claim proven fsync root cause. New fixture had5s for64durable
commits;existing overflow test already documents Windows fsync and uses90s/120s.
5e271dd aligns ONLY this write-heavy queue fixture to that established budget,
adds error-code diagnostic,and independently fixes detached shutdown revocation.
Expectations/capacity/product120s budget/storage durability/existing cancellation
latency tests unchanged;no ignored test,retry or production timeout relaxation.
Source5e271dd all5 PASS includes actual Windows reruns. Initial failure retained.

No dependency/manifest/schema/Cargo.lock/CI-workflow/frontend/new module/report
file in this batch. Existing build manifest/ACL/source/tests/docs changed.
Lock SHA2565d9e77af4d1e48c339e8927447d5685e21bdfe87b9292cfeab0b53c4abdb1ba0.
Manual installed-app IPC/Windows ACL/native read/preallocation/latency/copy/OS fault/
secret-safe panic-abort-spawn gates remain. Full native notices/SBOM/compliance and
installed-app manual smoke mandatory before release,NOT passed. Send disabled.

## Earlier verified batch — owned recovery / scoped revocation

This earlier checkpoint superseded snapshot-only lease/no-owned-recovery/
uncaught-worker-panic descriptions below;the current section above supersedes its
not-yet-wired startup/coordinator/IPC status. Historical results remain evidence only.
Backend1 PR1 merged192ceb5. PR2 OPEN DRAFT,no merge/release/deploy authorization.
No desktop startup/IPC/provider/UI send activation in this batch.

**Source fe81e4dc5fa4fde5cc69b17d0bde985223df7d22 / CI48495004091 ALL5 SUCCESS**,
API exact-head+required native credential steps verified;watcher exit0. Initial
source925bbf8/CI48494044518 also ALL5 SUCCESS,but predates the retained transport
ownership fix. Tests now73chat integrations (including subprocess probe),32HTTP/
worker/zeroize unit tests and4compile-fail doctests.17new tests beyond preceding
batch:13chat+4HTTP/worker. Actual native credential roundtrip/locked/missing-bus,
SQL23/frontend13/browser5,canonical fmt/strict Clippy,locked fetch/pinned audit/
licenses,new deb/AppImage/NSIS bundles/artifacts/unchanged-lock guards PASS.
Rust compiler evidence is remote CI,not local Cargo. Local SQL23/frontend13/lint/
typecheck/format/diff also PASS. Final documentation-only head follows PR checks.

### Cooperative ownership and restart recovery

- `ChatRuntime::open_owned(path)` acquires an exclusive std OS file lock BEFORE
  DB creation/migration/recovery. Legacy `open(path)` uses a shared lock and NEVER
  recovers globally. Shared/exclusive conflict applies across processes;second
  instance returns busy without altering running rows. No PID,heartbeat,age-based
  stealing or timeout-based recycling. Lock failures fail closed.
- Sidecar is canonical database path plus `.owner.lock`,persistent,never
  truncated/unlinked and contains no PID/paths/key. Existing sidecar symlink/
  directory rejected. Normal relative/symlink DB aliases canonicalized before
  selecting it. Protected local app-data directory is REQUIRED. This is cooperative
  backend ownership,NOT a filesystem adversary sandbox. Raw Storage/SQLite bypass,
  hostile replacement/TOCTOU,hardlink aliases and network filesystem locks are
  outside this guarantee;startup-wide ownership/path policy remains to wire.
- Owner-only startup recovery atomically marks running rows interrupted,retaining
  user/partial output,IDs/ordinals and completed history. Recovery failure rolls
  back the statement and returns no runtime;global recovery is now crate-private.
  Other DB connections do not recover as a side effect of Storage::open.
- `shutdown()` serializes with start admission,closes it,requests cancel and
  returns active count. It NEVER joins or proves that a provider/native call died.
  Runtime Drop requests shutdown;active workers keep the file lease. Closed
  admission returns backend_closed before appending another input.
- **Review fix:**HTTP pool/native teardown may outlive the turn worker's cancel
  acknowledgment. Therefore Control carries an independent Arc<File> lease too;
  every clone retained by HTTP Frames/JobControl keeps ownership until actual
  teardown/last clone drop. It does NOT retain RuntimeInner,avoiding an active-map
  Arc cycle. Even active_count0/result receipt does not prove ownership released.

Real OS tests include child-process shared/exclusive conflicts and child exit
WITHOUT destructors after persisted partial text,then recovery/reuse;lock before
fresh DB creation;idempotence/atomic fault rollback;canonical aliases/unsafe sidecar;
noncooperating provider+shutdown/drop lock retention;detached transport Control
retained after successful turn+runtime exit. No simulated PID ownership substitute.
The detached-Control fixture tests lifetime mechanics,not a real stalled OS DNS
fault. Real DNS/TLS fault/drain/native primitive latency remain gates.

### Scoped credential / HTTP revocation

- Vault serializes its own resolve/replace/delete across native operations. Each
  origin has a generation token. Replace/delete revoke old generation BEFORE the
  native attempt,even on denied/failed/uncertain write;other origin unaffected.
  Old lease api_key_for_origin returns credential_revoked for the bound origin.
- HttpTextProvider copies that token with its header snapshot;guarded Control is
  checked before opening and by BOTH producer and caller Frames while waiting or
  draining buffered text/Done. Revocation becomes cancelled,not completion. Frames
  retain the original guarded Control even if next is given an unguarded one.
  Unrelated turn Control is not cancelled merely by vault mutation or stream Drop.
- Explicit `revoke_all()` invalidates existing generations before future trusted
  config changes. Fresh resolve still reads actual native state after mutations,
  including failure;no retry or claim of rollback on uncertain OS writes. Config
  snapshot still cannot rebind a key to another origin.
- Scope is SAME VAULT instance only. Separate vaults/external keychain edits/direct
  SQLite config edits do not auto-notify it. A central owner/config/key coordinator
  must use this boundary and prevent concurrent re-admission before activation.
  Native mutex/DBus allocation/prompt/latency remain unchanged;waiting for a vault
  operation is not given a new universal deadline. Existing secret/header copies
  are NOT erased on revocation and blocked OS work can outlive caller cancellation.

Tests cover successful/failed mutation,scoped delete/explicit revoke_all/fresh reads,
real vault token reaching an already-constructed production HTTP header,revoked
constructor rejection,real loopback stalled headers and buffered text/Done rejection.
No real external inference or keys used;loopback injection remains test-only.

### Ordinary panic acknowledgment,not a diagnostic certification

Turn worker catches ordinary unwinds from provider open/stream/provider Drop or
trusted event sink,then performs ID-scoped interruption/release and returns a
fixed backend_failed acknowledgment. No false terminal success on failed outcome.
A provider Drop or terminal sink fault AFTER durable completion does not rewrite
completed history;reload DB state rather than inferring it from missing events.
Cleanup failure still reports backend_cleanup_failed and retains DB guard. Tests
prove reservation reuse and partial/terminal-state semantics. This DOES NOT alter
or redact the process-global panic hook,catch abort/double panic,guarantee arbitrary
unwind-destructor behavior or forcibly kill uncooperative code. Spawn/preparation
fault injection and safe diagnostics remain open integration gates.

No new report/module/schema/manifest/dependency/lock/workflow/frontend/IPC files in
this batch;only existing Rust/test/docs changed. Cargo.lock SHA256 unchanged:
5d9e77af4d1e48c339e8927447d5685e21bdfe87b9292cfeab0b53c4abdb1ba0.

**Backend2 remains INCOMPLETE.** Next integration:trusted owner startup+central
config/credential lifecycle and native send-stop-event IPC before UI. Linux DBus
preallocation,native prompt/latency/upstream-copy hygiene,real OS DNS/TLS/shutdown
faults,secret-safe diagnostics remain blockers. Installed-app manual smoke/full
native notices/SBOM/compliance remain mandatory before release,NOT passed.

## Historical metadata checkpoint — not current scope

Backend1 PR1 is MERGED as192ceb5; main push run48403561616 also SUCCESS.
[Draft PR2](https://github.com/wah-anggaaa/trulek-agent/pull/2) now contains only the
Backend2 delta (8existing source/test/doc/workflow files;1workflow diagnostic added),on the same active branch. User
approved commit/push and local main synchronization,NOT PR2 merge/release.
Feature321adca + ancestry-only mergef8f73bb;both merge parents' content was verified:
main matches the prior tested foundation exactly,and sync changes no feature tree.
No branch switching/creation,force-push or Backend1 reimplementation.

Fresh run48469939056 at f8f73bb **headless Linux+Windows jobs SUCCESS**,including all
42 Rust chat tests (5 new metadata tests),canonical cargo fmt,strict all-target
Clippy and unchanged-lock guards. Frontend job also SUCCESS (SQL23/unit13/browser5
and full existing gates). This is actual new-source compiler evidence,not a
substitute SQL/WASM-format or old Backend1 pass. At this documentation checkpoint
native jobs are still running;latest PR2 checks are authoritative for final native
results and newer docs-only HEAD. Local Cargo remains absent(exit127).
No OS secret store,HTTP/SSE or new IPC/UI send is enabled. Backend2 NOT complete.

## Historical metadata-slice scope and status

| Component                                                                     | Status                                                                   |
| ----------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| Local session/turn repository and schema v3                                   | Rust source implemented; production SQL tested directly with SQLite      |
| `create_session`, `list_sessions`, `list_turns` native commands               | Source/ACL registered; native IPC unverified; not wired into React       |
| Bounded text runner, provider trait, ordered events, cooperative cancellation | Implemented; Linux/Windows headless test command passed                  |
| SQL migration/constraint/query tests                                          | **23/23 passed** using Python standard-library SQLite                    |
| Rust mock-provider/repository tests                                           | **42 chat tests; both headless jobs passed at f8f73bb**                  |
| Provider HTTP/SSE transport, model config and OS credential store             | Metadata headless-tested in PR2; HTTP/SSE + OS store absent; fail-closed |
| Headless supervisor / native send-stop and event delivery to UI               | Headless CI passed; native send/stop wiring absent; send disabled        |
| Real tool loop/approval, external harnesses and full-host mode                | NOT IMPLEMENTED                                                          |

Python is a **test harness only**, not an app runtime, backend server or duplicate
implementation of the streaming runner. The SQL tests read the production `.sql`
files used by Rust `include_str!`. Their migration orchestration helper mirrors
the intended sequence; it does **not** execute `Storage::open`, rusqlite, Tauri,
Rust validation, the runner, cancellation, or provider mocks. Python's SQLite
library may differ from rusqlite's bundled SQLite. Those native gates stay open.

## Storage and migration

`Storage::open` now performs transactional v0/v1/v2→v3 migration, enables
foreign keys on each connection, and refuses versions newer than 3. No existing
user database was opened/migrated during this work; tests use disposable DBs.
A failed migration must roll back tables and schema version together.

- Session: opaque UUID, optional approved project ID, title, locale, backend,
  access mode and creation order. `None` is genuinely projectless, not all projects.
- Only `builtin` is accepted. Read-only and Workspace are stored enum choices;
  Workspace is the IPC default. Full host is deliberately rejected until an
  explicit confirmation/policy implementation exists. No tools are executed.
- Turn: opaque UUID, session ID, monotonic ordinal, user/assistant text, state,
  safe error category. Each session has at most one `running` turn (unique index).
- State: running → completed/failed/cancelled, or interrupted after explicit
  orphan recovery. Terminal updates and late deltas cannot modify terminal turns.
- SQL is parameterized; arbitrary errors/URLs/credentials have no error column.
- Session references prevent recent-project trimming from deleting their project
  identity. The recent list still shows at most 20 entries. More project metadata
  can remain stored when referenced by sessions; it is not silently orphaned.

Chat text is **locally persisted plaintext in the app-data SQLite DB**, not an
encrypted secret vault. Users may type sensitive content; do not promise such
text cannot be stored. No automatic file-context ingestion, credentials, provider
keys or raw provider errors are persisted by this slice. Secret-store integration
and privacy/export/deletion UX remain separate work; no destructive delete API
was added.

## Bounds and lifecycle

- Nonblank input, no NUL, at most 64 KiB UTF-8 bytes.
- At most 256 KiB output and 4,096 chunks, including empty chunks.
- Context: at most 40 completed same-session turns, with current input plus history
  at most 256 KiB. Retain a contiguous recent suffix, never failed/partial or
  another session's text. This is a byte bound, **not** a model token guarantee.
- Session pages: 50. History: at most 20 turns and 1 MiB text/page, ascending;
  continue using the last returned ordinal. No unbounded history IPC.
- Provider deadline: nonzero, at most 600 seconds. `Control` is cloneable and
  cancellation-safe across threads. Check before/after each provider operation,
  before accepting a delta/Done and before finalization; cancellation wins races.
- EOF without explicit Done, NUL data or an empty successful response is a protocol
  failure. A rejected over-limit chunk is not emitted/persisted. Previously saved
  partial text remains on failure/cancel.
- Save each accepted delta and terminal state before emitting the corresponding
  event. Storage failure returns a safe error without a false text/completion
  event. No automatic retry, resend or duplicate user message.

The stream interface is synchronous/cooperative: a concrete adapter **must**
observe `Control` during pending I/O and enforce the remaining deadline. This
trait cannot forcibly kill a non-cooperating provider. A headless background-worker service is now implemented in this same module
(see B2 below), but native IPC stop/event wiring is still needed. Do not call the
runner while holding the desktop-wide service mutex. No provider network worker
is currently exposed through IPC.

`interrupt_orphaned_turns` is explicit and **not invoked on connection open or
exported to renderer**. Its caller must first establish exclusive app/worker
ownership. Auto recovery without single-instance ownership could interrupt a
live worker in another connection/process. Crash recovery/single-instance guard
must be completed before enabling native send. A panic or storage error can leave
a running turn; do not silently call that completed.

## Provider and events

`Provider::open(Context, Control)` returns a `TextStream`; chunks are `Text` or
`Done`, failures are a finite safe enum. Production has only
`UnavailableProvider`, which returns `provider_unavailable`, never canned text.
Mocks exist only in the Rust test file. No API key/config goes through this trait
yet; actual HTTP transport, redirect/TLS/body/SSE limits, auth handling and secure
store require their own next slice.

Events carry sessionId, turnId, increasing sequence (from 1), and a nested `kind`
with a snake_case `type`: turn_started/text_delta/turn_completed/turn_failed/
turn_cancelled. Events are notifications; durable turns are the source of truth.
The sequence resets per turn; no replay/event journal promise is made. These
Rust types do not expose or depend on an external harness's event format.

## Verification

```sh
npm run test:backend:sql
# Requires a Rust toolchain; NOT executed successfully in this environment:
cargo test --manifest-path src-tauri/Cargo.toml --no-default-features --test chat
```

The attempted Cargo command failed before test execution: `cargo: command not found`.
Official rust-lang/rust latest GitHub release metadata was checked: 1.100.1 has no
attached toolchain assets. No untrusted third-party compiler was installed, and
no frontend/Python substitute is being called a Rust pass. Rust sources were
syntax-formatted with cached WASM rustfmt; canonical cargo fmt/Clippy are pending.

Rust mocks cover Unicode event order/reopen, partial failure, cancellation races,
pre-cancel and expired deadline, byte/chunk limits, EOF/empty/NUL rejection,
invalid input, context isolation/budget, project retention, safe default provider,
active-turn conflict/explicit recovery, persist-before-event, storage failure,
pagination and v1 migration. **Written is not passed.** Native CI is configured to
pick up these tests, but no GitHub run/push/PR was performed.

No UI changes means no new screenshots are appropriate. Four revision-04 captures
remain the current UI evidence; old captures removed at the user's request stay
removed. Next: run/fix Rust tests, then implement secure provider configuration,
credential store and a real bounded OpenAI-compatible transport against a local
mock server before enabling UI send. No live credentials are needed in chat.

## Testing review — Raffia reference (2026-12-09)

User correction: update existing documents in place; do not create more files or
Drive documents for every checkpoint. This review changes documentation only.
No Raffia source was copied, no Raffia test suite was run, and no new TRULEK test
pass is claimed from reading upstream tests.

Reviewed reference: `whyuangga/raffia-agent`, commit
`9308fecd79e843e28b2a6bbe1107defdf914e4b5` (MIT). Root and agent manifests,
agent Vitest config, desktop Vitest config, and `agent.test.ts`,
`providers.test.ts`, `db.test.ts` were read. Additional selected excerpts were
reviewed from `steer.test.ts`, `server_errors.test.ts`, `access.test.ts` and
production `llm.ts`/`agent.ts`/`server.ts`; not the entire repository.

### What the reference actually tests

1. **Real agent loop with an injected model stream.** `StreamChatFn` is an async
   generator accepting messages, tools, model, abort signal, endpoint and options.
   `runAgent` accepts `streamFn`, defaulting to the real `streamChat`. Tests inject
   deterministic text/tool-call/done chunks, invoke `runAgent` itself, and inspect
   the returned answer, emitted events and actual tool results. It is not an
   alternative implementation of the loop written only for tests.
2. **Real storage.** Tests construct `createRaffiaDb(":memory:")`, exercise the
   production store's folder/conversation/message methods, and close it in test
   cleanup. They check agent history separately from display activities. A mock
   model does not require a mock database.
3. **Real service boundary with fake inference.** `createServer({ store,
streamFn, plugins: null })` listens on an ephemeral port; tests make real local
   HTTP requests and inspect SSE plus persisted user/assistant messages. A missing
   model is rejected. These are server integration tests, not live-provider or
   installer tests, and do not need the desktop GUI.
4. **Provider routing and credential visibility.** `providers.test.ts` injects
   `fakeFetch` for endpoint tests and `mockStream` to inspect the selected endpoint.
   It checks that list responses do not contain the test key. This does not prove
   TRULEK's required OS credential-store behavior; do not adopt another project's
   secret persistence/fallback policy merely because its tests pass.
5. **Concurrency and cancellation at the boundary.** `server_errors.test.ts`
   holds a stream open with a gate, rejects another request to the same session
   (409) without storing the rejected user message, allows another session, and
   tests stop followed by a new message. Steering excerpts verify that stop does
   not consume queued user messages twice. These lifecycle assertions matter more
   than a screenshot or a happy-path final string.
6. **Separate runner suites.** Root `npm test` runs agent, web and desktop Vitest
   workspaces separately. Agent tests execute a TypeScript/Node backend; Vitest is
   not somehow compiling native Rust code.

### Apply the pattern to TRULEK, not the stack

- Keep Rust as the production owner of sessions, SQLite and provider calls; no
  TypeScript/Python duplicate backend to obtain a misleading green test result.
- Inject a provider/stream, clock/deadline and event sink at real backend seams.
  Our `Provider`/`TextStream`/`Control` and `run_turn` are an initial seam, but the
  current synchronous runner is not yet the async worker/supervisor needed for
  a real stop/request boundary.
- Exercise the production repository with isolated `:memory:` or temporary-file
  SQLite. Use temporary files for multiple connections/reopen. Python SQL tests
  remain supplemental; they cannot certify the Rust store or runner.
- Add coverage to the **existing** `src-tauri/tests/chat.rs` rather than creating
  another test-only model or a new document: rejected concurrent request must not
  append a user turn; another session must progress; cancellation must release the
  worker before a subsequent turn; late deltas must not modify the new turn.
- Once send/stop service exists, invoke its real service entry point with injected
  provider and event sink. Retain separate native IPC serialization/ACL tests.
  TRULEK uses Tauri IPC; do not add an Express/HTTP app server just to mimic Raffia.
- Use synchronization gates/barriers for timing-sensitive assertions where
  possible; do not rely on arbitrary sleeps as proof of cancellation correctness.
  Always close DBs/workers and restore any test environment overrides.
- Later, inject the HTTP client or use a local mock SSE server to test the real
  provider adapter's auth mapping, fragmented streams, disconnects, timeouts,
  request cancellation and response bounds. No live key or paid provider required.
- Do not copy Raffia's shell allowlist/access normalization or trust flags as a
  security guarantee; TRULEK's capability/policy and OS-secrets requirements remain.

### Correct gate separation

**Core/backend mocks do not require launching Tauri or a desktop GUI.** The planned
headless command is:

```sh
cargo test --manifest-path src-tauri/Cargo.toml --no-default-features --test chat
```

It needs the Rust toolchain, resolved core crates and their build prerequisites,
not WebKitGTK/WebView2/rfd desktop prerequisites when the `desktop` feature is off.
Cargo remains absent here, so the 18 written Rust tests are still unexecuted.
Do not report missing desktop GUI libraries as the reason that these headless
Rust tests cannot run. Native IPC/dialog/credential-store/installer tests stay a
separate gate. Existing totals remain **18 SQL passed / 18 Rust written-unrun**,
not 36 backend tests passed.

Reference source links:

- https://github.com/whyuangga/raffia-agent/blob/9308fecd79e843e28b2a6bbe1107defdf914e4b5/packages/agent/tests/agent.test.ts
- https://github.com/whyuangga/raffia-agent/blob/9308fecd79e843e28b2a6bbe1107defdf914e4b5/packages/agent/tests/providers.test.ts
- https://github.com/whyuangga/raffia-agent/blob/9308fecd79e843e28b2a6bbe1107defdf914e4b5/packages/agent/tests/db.test.ts
- https://github.com/whyuangga/raffia-agent/blob/9308fecd79e843e28b2a6bbe1107defdf914e4b5/packages/agent/tests/server_errors.test.ts
- https://github.com/whyuangga/raffia-agent/blob/9308fecd79e843e28b2a6bbe1107defdf914e4b5/packages/agent/tests/steer.test.ts

## B2 — headless lifecycle service, source checkpoint (2026-12-09)

The continuation updates existing files/documents only; no new files, Drive
items, UI changes, screenshots, dependencies, migration, or IPC grants were added.
B1 and the Raffia review above remain historical context; current counts are
**20 SQL passed / 26 Rust tests written and unexecuted**.

### Production implementation in the existing runner module

`ChatRuntime::start` now uses the same production preparation and text runner as
`run_turn`, not a test-only loop. It synchronously validates/claims a durable turn
before returning a `TurnHandle`/opaque `TurnTicket`. It rejects an already-active
session or runtime capacity before appending any user input. SQLite's unique
running-turn guard also covers separate runtime/connection instances.

Each accepted turn runs on its own Rust background thread with its own SQLite
connection. Provider I/O never holds the runtime's active-map lock or the desktop
service mutex. There is a maximum of four **active provider turns per runtime**,
not an OS/global thread sandbox. Multiple runtimes/processes have independent
capacity limits; per-session DB constraints remain shared.

`stop(session_id, turn_id)` only requests cancellation for that exact active ID.
It does not free the slot prematurely. Old stop tickets cannot cancel a new turn.
The caller keeps the handle until completion; dropping a handle or a timed-out
consuming `wait` requests cancellation but does not claim the worker stopped.
A provider that ignores control remains active until it returns. The handle's
result acknowledgment occurs only after provider/DB resources and reservation
cleanup. A terminal event is deferred until after the active slot is released.
Events still carry IDs/sequences; a caller must not merge events across turns.

Worker-owned cleanup interrupts only that exact still-running DB turn and removes
only its matching reservation. It never calls global orphan recovery. Completed/
failed/cancelled rows remain terminal. If cleanup storage access fails, an orphaned
DB running row can remain and will block unsafe retry; no false success is emitted.
A storage error emits no invented successful terminal notification. Failed thread
spawn removes the reservation and attempts targeted interruption.

Source review also closes two ordering gaps: a preparation/context-load failure
attempts targeted interruption of its already-claimed turn; the worker drops the
provider and original DB connection before publishing terminal/acknowledgment.
The callback is outside the active-map lock. Stale cleanup/stop is ID-scoped.

### Tests added to existing suites

Eight new Rust tests invoke **ChatRuntime itself**, real temporary-file SQLite,
and injected providers; channel gates control timing, rather than sleeps:

1. Same-session overlap rejects without storing extra input; another session can
   finish; stop holds the reservation until the provider returns; the next turn
   starts only after acknowledgment, without late text contaminating it.
2. Stale turn ID and wrong-session stop cannot cancel the new active turn.
3. Dropping the handle requests stop; terminal callback observes a released slot.
4. A second runtime is rejected by the real DB running-turn guard, with no extra row.
5. Four active turns bound the runtime; excess input is not stored.
6. Forced production DB delta-write failure yields a safe storage error, targeted
   interruption and no false terminal; later work can recover after fixing storage.
7. Wait timeout does not release a deliberately non-cooperating gated worker.
8. Invalid timeout/input creates neither user turn nor active reservation.

These increase the Rust file from 18 to **26 written tests, not passed tests**.
The gated fake has a finite receive timeout so a failed assertion does not leave
an intentionally infinite worker. Production has no gate/mock provider registered.

Two direct SQL tests were added to the existing Python test file: two real DB
connections enforce session conflict without extra user text while another
session proceeds; targeted cleanup and late cleanup leave a newer/other turn
untouched. These execute shared production SQL, **not the Rust ChatRuntime**.
The SQL suite was actually rerun and passed **20/20**.

### Checks, limitations and next gate

Actually passed this checkpoint: `test:backend:sql` 20, Vitest 13, browser regression
5, lint/typecheck/frontend build. Rust sources were syntax-formatted with cached
WASM rustfmt only; Cargo/compiler/Clippy remain unavailable/unexecuted. No native
or Rust-mock green result is claimed. Existing UI build asset hashes are unchanged.

The service is a source-level headless worker boundary, **not yet Tauri send/stop
IPC or live inference**. No event sink/native UI wiring, model config, credential
store, HTTP/SSE adapter or exclusive-process crash recovery has been enabled.
UI send remains disabled. Complete those separately after Rust tests run.

Event sinks must be nonblocking and must not panic. A blocked callback can retain
an OS thread even after its terminal slot is released; the four-turn cap is not
hard isolation of arbitrary callbacks. Provider cancellation remains cooperative.
Thread panics/unwind may trigger best-effort cleanup, but there is no panic-hook
redaction/containment or hard kill guarantee; this must be addressed before
untrusted transports/plugins or real credentials are introduced. Spawn-failure,
panic and cleanup-storage-failure injection are additional pending cases, not
silently covered by these eight tests. Runtime drop requests cancellation without
blocking UI shutdown and does not prove process-level worker termination.

## B2.1 — observable cleanup failure (2026-12-09)

This continuation edits existing files only. Current totals supersede the B2
historical checkpoint: **21 SQL passed / 31 Rust tests written, uncompiled/unrun**.
No UI/dependency/IPC/schema changes, screenshots or commit/push.

Normal worker completion now explicitly calls idempotent reservation release.
If the runner failed, it attempts ID-scoped interruption; if the runner already
persisted a terminal result, it need not reopen storage just to update zero rows.
Memory reservation removal is attempted even when DB cleanup fails. Any cleanup
DB/lock error yields the stable `backend_cleanup_failed` acknowledgment, not a
successful Turn or terminal event. An orphan running row remains the authoritative
DB guard against retry. The original error is not exposed with raw storage details.
If cleanup succeeds after a storage error, the original safe storage error remains.
`Ok(Turn)` (including failed/cancelled provider turns) confirms reservation release;
a wait timeout does not. A poisoned lock cannot be claimed successfully released.

RAII Drop is still a best-effort unwind fallback, not a second normal cleanup.
This does **not** catch panics or override the global process panic hook. Swapping
a global hook per worker is unsafe with concurrent workers and could alter Tauri/
other threads. Panic diagnostics/redaction, destructor panic/abort and spawn
failure injection remain open gates before live credentials/untrusted adapters.
Pre-worker preparation and spawn-error cleanup also remain best effort; the new
observable cleanup error applies to the accepted worker's normal completion path.

Five new tests in the existing Rust chat suite exercise the actual service:

- Partial provider auth/rate-limit/I/O/protocol/timeout failures persist the partial
  response and safe category, emit one failed terminal, release the slot and allow
  the next turn. Five categories within one test, not five extra counted tests.
- Provider-open failure using UnavailableProvider emits the safe terminal and lets
  a later turn run.
- Dropping runtime cancels, but a second runtime stays blocked until gated worker
  release; no premature recovery is claimed.
- Injected delta-write plus interruption failure reports `backend_cleanup_failed`,
  emits no false terminal, releases memory slot and leaves durable running guard;
  retry is rejected without extra input while another session can complete.
- Terminal callback observes provider Drop, released reservation and durable
  completed row through a separate production Storage connection.

These are **31 source tests, not 31 passes**. Explicit Cargo invocation again
failed at shell startup: `cargo: command not found` (exit127). WASM formatting only.
The new direct SQL test actually runs the shared finish query with an injected
interruption trigger failure, verifies unsafe retry rejection/other-session
progress, then explicit targeted cleanup. **SQL21/21 passed**. It proves SQL
behavior, not the Rust error mapping, lifetime/thread logic or panic containment.

Actually rerun this slice: SQL21, frontend13, lint/typecheck and format/diff checks.
Browser5/frontend build and npm license274/audit0 are earlier checkpoint results,
not rerun here; UI/assets/dependencies are unchanged. Existing Drive00/01/02 and
local docs are updated in place. Native/Rust compilation, HTTP/SSE/OS secrets,
IPC/event wiring and exclusive-process recovery remain not done. The user asks to
be notified after every work slice; finish each with changed scope, actual checks
and remaining blockers, without silently continuing or marking backend complete.

## B2.2 — buffered transport and two-PR boundary (2026-12-09)

Current totals: **21 SQL actually passed / 34 Rust tests written, uncompiled/unrun**.
User authorized continuing backend and splitting into two PRs if the work is large.
`gh pr view` found **no existing PR for the current branch**, not a PR awaiting merge.
No commit/push/PR creation is inferred from the scope discussion.

### Preferred event delivery boundary

`ChatRuntime::start_buffered` reuses production `start` and the exact same runner,
returning the handle plus an event receiver. Its fixed 64-entry channel uses only
`try_send`; it invokes no external callback on the worker. A full or disconnected
queue requests cancellation for that exact still-active session/turn ID, never a
newer turn. No unbounded event queue, renderer API, background HTTP server or new
dependency is introduced. Existing low-level callback `start` remains trusted-only.

Events are best effort: the delta is persisted before delivery. On overflow, the
DB can contain a delta absent from the queue, and the terminal event can also be
omitted. The handle result and reloaded bounded history are authoritative, not
receipt of a terminal event or silence. A transport must retain/drain the receiver
and watch acknowledgment. Dropping a receiver is detected at the next event send,
not proactively while the provider is blocked; drop/cancel the handle for an
immediate cooperative cancellation request. `try_send` does not forcibly abort I/O.
The short active-map mutex can still contend; this is not a lock-free/hard real-time
API. Byte growth per turn stays under the existing output cap; no promise of an
end-to-end UI byte queue exists until IPC transport is actually implemented.

Three tests added to the existing Rust file: ordinary ordered events/durable
completion; an undrained queue saturates at64 and cancels with partial persisted
text/omitted terminal before a successful next turn; receiver disconnect during a
gated turn cancels only that turn while another session completes. These are
**written, NOT executed**. Also removed an unnecessary mut from a prior test reader
that would warn under the future strict Clippy gate. No Rust pass is claimed.

### Independent headless CI, not a reported green run

The existing workflow now has a separate Linux/Windows `backend-headless` job,
without Node/frontend/GTK/WebKit setup, running core tests and no-default-feature
Clippy. This prevents desktop dependency setup failure from hiding core results.
Desktop/native tests and packaging stay in their own job; neither job has run on
GitHub. All jobs still bootstrap resolution until a genuine Cargo.lock is resolved,
reviewed and checked in; switch to locked-only before merge, never fabricate a lock.
Rust1.100.1 GitHub release metadata was checked (no binary release assets); Cargo
is absent locally. Registry/toolchain access prerequisites remain unresolved.

### Proposed backend PR scopes / exit gates

1. **Backend1 (this branch):** existing foundation/UI baseline, session/repository/
   SQLite migration, bounded text runner, cooperative lifecycle/cleanup, buffered
   events and injected real-code headless tests. Exit requires actual Rust/core
   tests, fmt/Clippy, reviewed lock/licenses and applicable native regression gates;
   do not mark merge-ready from Python SQL. Panic/diagnostic/spawn-failure and
   ownership limits must either be resolved or remain explicit blockers before
   exposure to real secrets/untrusted adapters. Do not delete existing frontend
   work to manufacture a backend-only diff.
2. **Backend2 (later PR/session):** safe provider/model config, OS credential store
   with no plaintext fallback, bounded HTTP/SSE adapter with mock HTTP server,
   owned restart recovery, native send/stop/event wiring and platform verification.
   Enable UI send only after the relevant real backend gates. Tool/approval/MCP/
   Skills/DSH/OpenCode remain later roadmap milestones, not silently included as
   already-complete text backend.

Arena tracks only this branch: no second branch/PR was created or switched to.
Publish changes/CI only with explicit commit/push/PR authorization. Current slice
actually reran SQL21, format and diff checks; no frontend/browser/build/license
rerun. UI unchanged, no new files/docs/screenshots/dependencies/IPC/migrations.

## Backend1 publication and first real Rust CI (2026-12-09)

This section supersedes historical statements that all Rust tests are unrun or no
commit/PR exists. The user approved proceeding after the request to commit/push/
open a draft, and explicitly requires **audit before merge**. Draft PR:
https://github.com/wah-anggaaa/trulek-agent/pull/1 . No merge/release/deploy.
Implementation commit3ad4b96; diagnostic follow-ups29e737b/6d8b315/ed1e6a7;
fix commitdc6c2e8. All work remains on arena/a5926a40-trulek-agent.

First CI48384303297 passed Linux headless tests/fmt/Clippy and frontend checks,
but Windows headless failed, and Linux cargo-deny failed. Diagnostics were not
initially downloadable because GitHub redirects logs/artifacts to hosts outside
this sandbox's outbound allowlist. Existing workflow now publishes a bounded
failure tail as one escaped annotation (25 lines); it preserves command exit status.
No tests/advisories were disabled, no continue-on-error or risk ignores added.

Run48387210687 identified Windows chat33 passed/1 failed: the64-delta overflow
test's five-second wait timed out during durable SQLite writes. Only that test's
provider budget is now90seconds/wait120seconds, retaining an undrained64-entry
queue, exact partial persistence assertion and required cancelled state. Other
channel-gate bounds and production Control limits are unchanged. No sleep/retry/
skip or mock DB was introduced.

Cargo-deny reported RUSTSEC-2026-0459 (bundled SQLite before3.54), with the old
rusqlite0.38/libsqlite3-sys0.36 chain. Updated rusqlite to exactly0.43.0 (upstream
release also fixes later use-after-free issues, MSRV1.89) and native picker rfd to
exactly0.18.0 (MIT/MSRV1.92; refreshes old native dependency chain). Upstream tagged
manifests/release notes were inspected through GitHub. These remain inside project
Rust minimum/toolchain requirements. No security waiver was added; CI tests API
compatibility and migration persistence. Python SQL uses its own SQLite, not proof
of the newly bundled library version.

**Actual CI at dc6c2e8:**
https://github.com/wah-anggaaa/trulek-agent/actions/runs/48388527843

- Linux/Windows backend-headless jobs passed: all core test targets, including
  the34-test chat suite, canonical cargo fmt check and strict headless Clippy.
- Linux/Windows native cargo tests and strict all-target Clippy steps passed.
- Linux/Windows cargo-deny steps passed after dependency updates.
- Frontend pipeline passed, including unit/browser, production SQL, licenses,
  npm audit, lint/typecheck/frontend build. No screenshot regeneration.
- Linux deb/AppImage and Windows NSIS packaging jobs passed. This is build/
  bundle validation, not installer execution or manual desktop smoke testing.

### Still not Backend1 merge-ready

CI genuinely resolved Cargo.lock and uploaded artifacts. The repository still
has no reviewed/committed lockfile; all jobs currently bootstrap a new resolution
before their --locked commands. This is not reproducible locked-only CI. An attempt
to download the lock artifact failed at the redirected storage host. Do not
fabricate a lock or bypass outbound restrictions. Retrieve/review the generated
lockfile through an available authorized path, commit it as the required build
input, then replace generation with locked-only resolution/test/build and rerun.
This is an explicit unfinished gate, not hidden as an audit-only nit.

A separate full diff/security/license/ownership/panic/diagnostic audit is still
required before merge, with scope decisions for real provider/credential paths.
Default callbacks, cooperative cancellation, exclusive-process recovery and
panic hooks retain the documented limits; no real secrets/inference exposed.
Manual native launch/restart/folder-picker/installer and accessibility smoke tests
are still not done. Headless/platform tests do not certify those interactions.
Backend2 remains provider/config/OS secrets/HTTP-SSE/recovery/send-stop-event IPC.
Notify user with exact pending status; keep PR draft, never merge automatically.

## Backend1 committed lock and locked-only CI (2026-12-09)

Supersedes the lock-retrieval blocker above. The user requested continuing Backend1
on the same branch; no merge is authorized before a separate audit. Actual Cargo
output was retrieved through bounded GitHub check annotations in bootstrap run
48391760203, Linux headless check148617408654, source commit1db7401. No credentials,
conversation/workspace contents or third-party instruction were sent; only this
repository's generated dependency metadata. No write permission was added to CI.

The complete13/13 zlib/base64 snapshot parts were decoded as data and the raw bytes
verified against the runner's SHA-256 before the lock was written:
`4d783660b926f1a81a10dff897bea7c64a76711e7c40910ce21d3438fcc39779`.
Structural review: lock format4;442 package entries; only local trulek-agent lacks
a source; every external source is crates.io and has a64hex checksum; no external
Git/path sources; all1335 dependency edges resolve unambiguously; no duplicate
(name,version,source) entries.22 names have multiple versions, not22 missing or
ignored advisories. Root dependencies match Cargo.toml. This is provenance and
structural review, not a claim to have read all dependency source or audited every
license/unsafe implementation. Cargo fetch/tests/deny are additional CI gates.

Committed exact versions include rusqlite0.43.0/libsqlite3-sys0.40.0,rfd0.18.0,
Tauri2.13.0/tauri-build2.8.0,cap-std/cap-fs-ext4.0.3,serde1.0.230,uuid1.29.3,
tempfile3.27.0. File is112581bytes; not a manually synthesized lock. Cargo.lock is
a required new build input, not another progress/report document. No new module,
mock implementation, UI, screenshots or runtime feature was added in this slice.

Commitbc2be31 adds the real lock and removes bootstrap generation/snapshot transfer
from the final workflow. Fetch uses --locked; tests and Clippy retain --locked;
cargo-deny check uses --locked and the tool version is pinned0.22.3 with its own
published --locked install. Tauri build forwards `-- --locked` to Cargo (CLI help
verified locally). Post-job git diff checks reject a changed app lock. Bootstrap
notices were temporary, removed from the active workflow after retrieval.

Commitsb822c63/a57c1ed retain the generated deb/AppImage/NSIS files as7-day audit
artifacts; access follows the repository's visibility (this repo is public), not
a private-artifact guarantee. No release/tag/installer execution was performed.
Do not publish user secrets/data or portray these unsigned bundles as a release.
Existing lock artifacts now carry validated rather than resolved names.

Locked-only source verification is tracked by
https://github.com/wah-anggaaa/trulek-agent/actions/runs/48392729404 and subsequent
PR1 checks. Local Cargo remains absent; local SQL21, format and diff checks passed.
The previous all5-job green run48388527843 is evidence for the implementation,
not a substitute for locked-only validation. Final current checks must be read
before calling the automated Backend1 boundary ready for audit.

### Completion vs audit/release boundary

Backend1's deliverable is repository/runner/lifecycle/buffered transport, the
committed dependency graph and passing automated platform gates. A green locked
run makes this implementation boundary **ready for audit**, not automatically
merge-ready, a finished coding agent or a release. Full independent diff/security/
license/privacy/panic/ownership audit, manual native install/launch/restart/folder
picker/accessibility smoke and review of full native notices remain open before
merge/distribution as applicable. Backend2 remains secure provider/model config,
OS secrets, bounded HTTP/SSE, owned restart recovery and send-stop-event IPC. UI
send disabled. Never merge or mark real inference ready from these tests alone.

## Pre-merge code audit — 2026-12-09 (supersedes ready-for-audit status)

User now authorizes direct merge after audit completion. This is conditional,
not permission to mark unknown/manual gates passed or bypass failed checks.
PR1 remains draft while review/verification is incomplete.

### Reviewed surfaces and finding

Read/reviewed production runner/provider/repository/storage and SQL, workspace
capability reader, native commands/build-generated permissions/main-window ACL,
CSP, frontend IPC selection/fixtures/plain-text rendering, CI least-privilege and
pinned actions/lock guards, npm inventory/runtime notices and Rust source policy.
Searches of tracked paths found no committed `.env`, SQLite user DB, screenshot,
credential file or obvious runtime logging/eval/raw HTML/process/network API in
app source. These are scoped inspection results, not proof of no possible secret
or vulnerability and not an independent security/legal certification.

**A1 — medium, reproduced and fixed:** SQLite CHECK passes NULL. Schema2 accepted
`cancelled,NULL` and `interrupted,NULL`; the Rust normal path supplies codes, but
the claimed database invariant was false. f069fbc adds required migration
0003_turn_state_integrity.sql and schema3, wrapping the state/code predicate with
`IS TRUE`. This is a necessary migration input, not a new progress/report file.
Do not just edit historical migration2: existing schema2 databases must upgrade.

Upgrade rebuilds turns inside the existing transaction, preserves row IDs/text/
ordinals/states, project/session links and both unique guards, then updates version.
It does not silently repair invalid legacy rows: constraint failure rolls back
DDL/data/version to2 and produces safe storage failure. Orphans stay running, not
automatically recovered. Future schema >3 refused. Three new real rusqlite tests
(total37 chat) cover the 25 state/code combinations for BOTH direct INSERT/UPDATE,
valid v2 upgrade/index/FK/reopen and malformed v2 rollback/no data repair. Two new
SQL tests plus expanded null cases bring the shared production-SQL suite to23.
Local SQL23 pass; canonical compiler/fmt/Clippy must pass in CI (Cargo absent here).

**A2 — medium documentation correctness, fixed in active docs:** README still
claimed no chat contents persisted and no CI/committed lock. It now explicitly
says plaintext session/user/partial assistant text is stored, not an encrypted
vault, and accurately distinguishes passed packaging from unrun installer smoke.
Old checkpoints in progress/acceptance remain labelled historical, not current.

### Boundaries retained, not newly certified

No real provider/secret/tool/process/network/send-stop IPC path was introduced.
Callback/provider implementations remain trusted and cooperative; no OS sandbox,
forced thread termination, panic-hook redaction or destructor-abort containment.
A panic may invoke the process hook and unwind cleanup before captured provider
resources finish dropping; no normal success acknowledgment is promised on panic.
Pre-worker spawn/preparation cleanup is best effort; durable rows may block retries.
These are mandatory Backend2 integration blockers before live keys/untrusted
adapters, not verified fixes hidden behind catch_unwind. No blanket crash recovery.

**Open audit/acceptance blockers:** native install/launch/IPC/picker/restart and
manual accessibility smoke on Windows/Linux are not executed in this environment.
Complete artifact-specific native SBOM/notices/system-library compliance is not
automatically established by cargo-deny and remains a distribution gate. Pinned
Node20-based actions emit a Node24-forcing deprecation warning; nonfailing, not a
claim of current action major versions. No branch protection is configured on
main (GitHub API read); do not treat mergeable=true as a passed policy review.

Post-fix CI starts with run48396803670 at f069fbc; consult final PR1 checks for the
latest doc commit too. Do not merge until relevant pre-merge acceptance is actually
closed; do not reinterpret a green source/build job as manual desktop verification.

### Audit closure and explicit user decision (2026-12-09)

Post-fix locked-only run48397203925 at11e5bca completed all5 jobs SUCCESS:
headless Linux/Windows (37 chat tests),native-feature tests/Clippy/cargo-deny,
frontend SQL23/unit13/browser5/build/licenses/audit,deb/AppImage/NSIS packaging,
audit artifacts and unchanged-lock guards. No remaining blocker identified in the
reviewed bounded source scope after A1/A2 fixes. This is not an independent/full
third-party source audit or a claim of safe future untrusted adapters.

User was explicitly presented with the unresolved manual/native gate and chose
**“Merge fondasi; smoke wajib sebelum rilis”**. This changes that gate's timing,
not its test result. Earlier manual-before-merge wording in historical checkpoints
is superseded by this decision. Source audit is complete; direct foundation merge
is authorized after final documentation HEAD CI goes green. Do not ask again for
unconditional merge permission. Live PR1 is the source of truth for actual merge
status; this pre-merge commit does not preclaim a merge.

Mandatory before release: manual install/launch/native IPC/folder picker/restart/
accessibility on Windows/Linux,full native artifact notices/SBOM/compliance. No
release/tag/deploy authorized. No enablement of provider/config/OS secrets/send
or stop/event IPC. Existing panic/unwind/destructor/spawn/cooperative-I/O/ownership
limits remain Backend2 integration blockers before live secrets/untrusted adapters.
This is foundation source merge,not completion of the coding-agent product.

## Backend2 first implementation slice — bounded provider/model metadata

Not complete Backend2. `ProviderPreset` currently enumerates OpenAI and DeepSeek
fixed HTTPS origins only. These are initial configuration presets, not a promise
of API/model availability or successful real-provider integration. No credentials
or network requests were used to verify their live service behavior. Custom URLs,
localhost/HTTP/proxies/headers and arbitrary endpoint input are not enabled; a
later custom-origin feature needs proper URL parsing, explicit user trust and
origin-bound credential handling, not ad-hoc string acceptance.

`ProviderConfig::new` requires a1..128byte ASCII model ID starting alphanumeric,
then alphanumeric or `- _ . / :`; no spaces/controls/NUL/query characters/URL form,
no silent trim/default-model fallback. Model is a future JSON value, never a path,
URL suffix or header. Private fields/no Deserialize implementation prevent
bypassing construction via current APIs. Debug redacts model; serialization is
non-secret metadata only. There is no key/token/header input field or secret API.
A user can still paste sensitive ASCII into a model field; do not promise this
metadata is an encrypted vault or an all-purpose secret detector.

Storage uses the existing preferences table, no new schema/dependency/lockfile.
Only `chat.provider_preset` and `chat.provider_model` are written inside one
IMMEDIATE transaction. Getter reads both through ONE SQL statement/snapshot and
revalidates known preset/model; malformed/incomplete/unknown stored values produce
safe storage error instead of falling back to another origin/model. Missing both
means unconfigured. Scoped idempotent clear removes only those two metadata keys,
not locale/projects/sessions/history/credentials. Config clear is NOT credential
deletion: an OS secret backend does not exist yet. This API is not exposed to the
renderer/native commands or automatically consumed by the runner. Production
UnavailableProvider stays fail-closed even after valid metadata is stored.

Five tests in the existing chat.rs target real production types/Storage/rusqlite:

1. model length/ASCII/control/URL validation,fixed origins,redacted Debug;
2. fresh/read/update/reopen/scoped idempotent clear without touching locale/chat;
3. missing one field/unknown preset/corrupt model rejected from actual SQLite;
4. trigger-injected failure on second write rolls back both fields,including view
   from a separate connection;
5. saving config does not make UnavailableProvider infer or emit assistant text.

Actual checks: existing production-SQL suite23/23,frontend13/13,lint,typecheck,
format/diff PASS locally. Four literal configuration SQL statements extracted
from production repository.rs were also executed directly against disposable
SQLite (fresh/read/write/fault rollback/scoped-clear smoke PASS). That ad-hoc SQL
smoke is NOT Rust validator/rusqlite/provider execution or five new passing Rust
tests. The5 new tests and canonical Rust fmt/Clippy await real compiler/CI. WASM
formatter only; `cargo test --no-default-features --locked` attempted,exit127.
No new test-only backend,production mock,UI/doc file/screenshot/dependency added.

Next bounded slice: real OS credential-store implementation (explicit supported
Windows/Linux backends,fail closed when unavailable/no plaintext fallback),with
origin/account binding,redacted secret types,no read-secret IPC and fault tests.
Only after that add bounded HTTP/SSE and local mock-server integration tests. A
turn must snapshot config+matching credential origin before I/O;changing settings
must never rebind a live turn's key. Existing panic/diagnostic/owned-recovery/worker
resource limits remain before live secret/provider exposure. No live provider,
UI send/stop/event IPC or untrusted adapter is enabled by this metadata slice.

### Publication authorization for Backend2

User selected “Ya,buka draft PR#2”,explicitly permitting commit/push and local merge
of main into this same active branch before opening a draft. Backend1 was squash
merged,so synchronizing ancestry is needed for a Backend2-only diff rather than
re-publishing the entire foundation. No new branch,branch deletion,force-push,
Backend2 PR merge or release. This doc checkpoint is before fresh CI results;
never count the old Backend1 suite as this new code's verification.

### Backend2 publication and first actual compiler evidence

Draft PR2 opened on existing branch after explicit permission. Backend1 squash
history caused expected add/add conflicts during main synchronization;resolved
only after proving main tree exactly equals f15a3c3,and resulting merge tree
exactly equals the already-committed321adca feature tree. Main is now an ancestor,
so PR2 shows7changed files/Backend2 only,not the entire foundation. No force push,
branch creation/switch or user work removal.

Headless Linux148891322335 and Windows148891322464 in run48469939056 SUCCESS,
including42chat/canonical fmt/strict Clippy/lock guard;frontend148891321953 SUCCESS.
This supersedes the initial unrun/unpublished statements in the first-slice log
above. Native jobs/latest docs HEAD remain tracked on live PR2 checks;do not
convert those into manual native smoke. PR stays draft,Backend2 incomplete.

### Native CI audit-tool setup failure (no bypass)

Run48470452459 at1727de1:frontend and both headless jobs PASS;Windows native
cargo test and strict Clippy PASS,but pinned cargo-deny0.22.3 installation FAILED
before app dependency audit or NSIS packaging. Available check annotations only
report exit1,not a root cause;do not label this a compiler,app-test or transient
network failure without evidence. Linux native audit passed and packaging was
still running when the diagnostic push superseded it. Final result is not all5.

6a0dda8 wraps the SAME pinned/locked install with bounded25line escaped diagnostic
annotations,preserving its actual exit code. No retry,version/advisory waiver,
continue-on-error or skipped test/audit. PR2 now8changed existing files rather
than7;the eighth is existing CI workflow diagnostics,not another module/report.
Fresh diagnostic/final PR2 checks remain authoritative;backend stage incomplete.

## Local Rust/Cargo setup attempt — verified environment blocker

User correctly requested a local toolchain before continuing Rust development.
Cargo is a prerequisite,not a final product stage. No app code/dependency/toolchain
pin was changed in this setup attempt. This note is saved locally; publishing a
docs-only CI rebuild is not needed to prove a failed network preflight.

Observed checks:

- Linux x86_64;Rust/Cargo/rustup absent from PATH;no existing toolchain/archive
  found in inspected standard locations. C/C++ compilers and make are present.
- sudo is available,but apt has no local Rust/Cargo/rustup candidates and no cached
  .deb packages,so an offline apt install is not available. This is NOT evidence
  that the packages do not exist in upstream distribution repositories.
- Official manifest preflight for
  `https://static.rust-lang.org/dist/channel-rust-1.100.1.toml` and installer host
  `https://sh.rustup.rs` both failed with curl exit35:
  `SSL_ERROR_SYSCALL`. These hosts are not reachable from this sandbox under its
  current egress setup. No installer script was downloaded/executed.
- Official GitHub Rust1.100.1 release exists but has no uploaded binary assets;
  a source archive alone is not a bootstrap compiler/Cargo installation.

Result: **local Cargo/Rust installation NOT completed**. No TLS verification was
disabled,no random binary mirror used,no pin downgrade,source bootstrap,system
package change or Cargo.lock regeneration. Do not claim installation or local
Rust test success. Backend2 exact-head CI48471493248 remains ALL5 SUCCESS at
108c1cb;that compiler evidence is still remote,not local.

To unblock: make the official Rust distribution host reachable,or provide official
Linux x86_64 Rust1.100.1 toolchain/component archives with verifiable provenance/
checksums (rustc,cargo,std,rustfmt,clippy). Then install the pinned toolchain and
run core tests `cargo test --manifest-path src-tauri/Cargo.toml
--no-default-features --locked`,canonical fmt and strict headless Clippy. Native
WebKitGTK/display/install checks and Windows verification remain separate;local
Cargo alone does not certify them. Existing PR2 stays draft,no merge/release.

## Option1 selected — CI-first development with bounded caches

User explicitly chose option1:continue through working CI rather than block all
Rust work on sandbox egress. This is NOT a local Cargo installation or permission
to skip platform checks. Existing local-setup evidence above is published with
this workflow change;old 'saved locally only' wording records the earlier check.
PR2 stays draft,no merge/release/deploy/provider/send activation.

Workflow cache design:

- Official actions/cache6.1.0 restore/save pinned to commit
  55cc8345863c7cc4c66a329aec7e433d2d1c52a9,manifest/runtime/outputs reviewed via
  GitHub API. Node24 action on hosted runners,no new application dependency.
- Registry index/archive/source cache plus only target debug/release .fingerprint,
  build and deps directories. No whole CARGO_HOME/rustup cache,credentials/config,
  git auth/advisory DB,user DB/workspaces,incremental directories,final executable
  or bundle cache. Bundles are rebuilt and uploaded every native run.
- Keys separate OS image label,architecture,headless/native lane,Rust/Cargo verbose
  fingerprint and hosted ImageOS/ImageVersion,toolchain/manifest/lock/workflow hash,
  plus app/test/migration/frontend/build-input hash. Missing image metadata uses
  per-run/attempt identity rather than cross-run reuse. Restore fallback stays in
  the SAME image/compiler/lane/lock graph;no cross-OS/lock/toolchain fallback.
- CARGO_INCREMENTAL=0 avoids generating unpersisted incremental state;compiler
  artifacts are an optimization only. Cargo fetch/tests/Clippy remain --locked,
  fmt/tests/audit/packaging/lock guard always execute,never conditional on cache.
- cargo-deny0.22.3 is installed --locked to an isolated RUNNER_TEMP root on an exact
  tool-cache miss. Only its bin directory is cached;no global Cargo install
  metadata or other binaries. Key includes OS/arch/compiler/image/version/graph;
  no partial fallback. Exact executable --version is checked EVERY run,including
  cache hits;wrong/missing binary fails. Direct selected executable performs the
  same locked check (upstream CLI parsing reviewed),not an arbitrary PATH binary.
- Tool cache saves only after successful version check;build cache saves only
  after successful checks. Advisory DB is NOT cached;no --offline/disable-fetch or
  advisory/license waiver. GitHub's ref/base cache visibility remains in force;
  caches are not a secret vault,signature,security attestation or privileged
  trust channel. No token permission increase,force-push,new branch or secret.
- Cold/warm exact-hit state is reported as short check notices. Cache misses and
  eviction must lead to normal builds,not skipped tests;space/speed are not
  guaranteed. Bump cache epoch/pin to discard an invalid archive,not bypass checks.

Local checks:Prettier/YAML parse/all Bash syntax PASS;static comparison proves same
five jobs,matrices,timeouts,read-only permissions and unconditional mandatory
fetch/fmt/test/Clippy/package commands. Shell guard tests with synthetic binaries
cover correct/wrong/missing tool version and nonzero install/audit exit propagation.
These are workflow harness tests,NOT local Rust execution. PyYAML6.0.3 installed
only under ignored .cache/ci-yaml for validation,no app dependency/lock changes.
Cold population and same-commit warm rerun still require actual CI observation;
latest PR2 checks/notes are authoritative. Do not claim speedup or cache hits
from YAML alone. This slice changes CI/docs only,not credential/network/runtime.

### Observed cache validation — commit3e99c1c,run48475073112

Both attempt1(cold) and same-commit attempt2(warm) finished ALL5 SUCCESS,verified
through GitHub Actions jobs/check annotations and bounded watcher exit0. This is
remote CI evidence,not sandbox Rust execution. Same required native/headless
Rust tests/fmt/strict Clippy/locked cargo-deny check,frontend checks and newly
built deb/AppImage/NSIS bundles/artifact uploads/lock guards all successful.

| Job              | Cold attempt1 | Warm attempt2 | Observed warm cache             |
| ---------------- | ------------- | ------------- | ------------------------------- |
| Linux headless   | 52s           | 35s           | Build exact hit                 |
| Windows headless | 2m05s         | 2m19s         | Miss;normal build/tests passed  |
| Linux native     | 9m17s         | 3m45s         | Build and audit-tool exact hits |
| Windows native   | 9m20s         | 4m15s         | Build and audit-tool exact hits |
| Frontend         | 53s           | 1m04s         | Existing npm cache unchanged    |

Job elapsed times exclude queue;one pair is an observation,not a benchmark or
future guarantee. Linux native decreased332s(~60%);Windows305s(~54%). Cache restore
itself cost39s Linux/65s Windows. Tool compilation(92s/118s cold) was skipped on
exact hits,but tool version checks AND online locked audits still passed
independently. Bundles rebuilt successfully in both attempts;no audit/test skip.
Windows headless did NOT speed up. Cache API lists distinct compiler/runner
fingerprints for its two attempts(3fd9a32f… versus bbda9940…),same graph/source
hashes,so no unsafe fallback occurred. Exact cause within image/compiler inputs
is not proven:job-log redirected blob downloads fail from sandbox egress;do not
invent a runner version or claim a universal warm hit. API shows successful
archive creation for the new key. This miss validates normal uncached operation.

Cache API shows native archives about1.43GB Linux/1.28GB Windows;registry/headless
about239MB/228MB and audit tools about4.9MB each. Cache quota/transfer overhead
and image churn remain tradeoffs;no promise to retain archives forever. No
application source,manifest or lock changes in this optimization. Cargo.lock
SHA256 remains4d783660b926f1a81a10dff897bea7c64a76711e7c40910ce21d3438fcc39779.
PR2 remains OPEN DRAFT,no merge/release/deploy/manual native smoke passed.

## Backend2 continuation — injected credential boundary (not native storage)

Implemented next backend slice in chat/credentials.rs,with production-type tests
in existing tests/chat.rs. No new report document. This is NOT completed OS
credential integration:Windows Credential Manager and Linux Secret Service
adapters,dependency/source/license review and native-store smoke/fault tests
remain TODO. No plaintext fallback or live/mocked adapter registered in startup.

Boundary design:

- Secret owns a bounded1..4096-byte visible-ASCII buffer;reject empty/whitespace,
  control/NUL/CR/LF/DEL/non-ASCII and oversized bytes,without trimming or inferring
  token prefixes. No Clone/Serialize;constant redacted Debug hides value/length.
  This does NOT guarantee memory zeroization,page locking or absence of explicit
  backend copies;zeroization/native buffer cleanup remains a pre-activation gate.
- CredentialStore is trusted injected backend code (Send+Sync),with read/replace/
  idempotent scoped delete and fixed enum errors only. Adapter contract requires
  OS-only storage,bounded native reads,atomic replacement without delete-first,
  and no raw error propagation. Mock tests establish boundary behavior,NOT those
  native guarantees. No env/file/SQLite/subprocess fallback,no hidden retries.
- Targets are backend fixed preset+canonical HTTPS origin accounts in namespace
  ai.trulek.provider.v1,not arbitrary user-controlled service/account/path/model.
  Separate OpenAI and DeepSeek entries;changing models shares that provider entry.
- Vault holds no SQLite handle,does not mutate config or cache reads/absence/errors.
  Missing is Option::None;locked/denied/unavailable/storage/corrupt are failures.
  Returned bytes are revalidated,invalid stored values become credential_corrupt.
- Resolve consumes a validated config snapshot and returns an immutable,non-Clone,
  non-Serialize lease. Fixed chat-completions endpoint and exact canonical origin
  guard prevent changing that lease's provider identity via metadata edits.
  Backend adapter access is intentionally explicit;not an IPC secret response.
  The future HTTP adapter MUST parse the ACTUAL destination,derive canonical
  origin,disable redirects/proxy credential leaks and enforce TLS/timeouts. A
  caller-supplied matching string is NOT proof of a safe HTTP request.
- Configuration clearing and secret deletion remain separate. Rotation/deletion
  affect future reads,NOT existing leases;active-request cancellation/revocation
  coordination is still required before production. Do not claim global atomic
  config+OS-store transaction,immediate revocation or OS keychain readiness.

Added18 Rust regression tests (60chat total),covering all256 byte values,bounds,
redaction,fixed target identity,separate presets/missing/no fallback,rotation,
scoped/idempotent deletion,failure propagation/non-retry,malformed stored values,
uncached reads/failures,origin mismatch/spoof strings,both fixed endpoints,
config snapshot behavior,code-only errors and unavailable-store fail-closed.
Actual SQLite test verifies the synthetic key is absent from all created DB
files,config edits cannot rebind a lease,metadata clear does not delete the key,
and UnavailableProvider remains unavailable. This uses in-memory fault injection,
not a native store. Four compile-fail doctests prohibit Clone/Serialize on Secret
and CredentialLease;must be executed by real Cargo in CI,not inferred from source.

Local SQL23/frontend13/lint/typecheck/Prettier/diff pass. Rust source parsed and
formatted with existing ignored WASM formatter,NOT cargo fmt/test/Clippy. Local
Cargo remains unavailable as previously recorded. New Rust60+4 doctest/canonical
fmt/strict Clippy/native packaging/audit results are pending actual latest-head
CI. No dependency/manifest/lock/schema/network/IPC/frontend changes. PR2 remains
OPEN DRAFT,no merge/release/deploy;Backend2 INCOMPLETE and send disabled.

### Credential-boundary source verified — d5d0936/run48479753028

GitHub API verifies ALL5 SUCCESS at source commit
d5d09366efe31e0e95d7a955b03b32d7d540a162;watcher exited0. Both headless lanes and
both native lanes executed the unchanged cargo test commands (no filters/ignore
flags):60chat tests,including18 credential-boundary regressions,and4 compile-fail
doctests. Canonical cargo fmt,strict Clippy,locked fetch/cargo-deny version+audit,
frontend SQL23/unit13/browser5/build/license checks and newly built Linux
deb/AppImage + WindowsNSIS upload/lock guards successful. Native Linux4m03s,
Windows4m54s;headless Linux30s/Windows1m47s;frontend1m20s. These are remote,not
local Rust results. Existing pinned action Node20-deprecation warnings remain
(nonfailing);no action/permission/gate change in this slice.

Scope outcome:injected credential boundary **implemented and CI verified**;
actual OS secure stores and all previously listed memory/HTTP/lifecycle gates
**NOT done**. Mock rotation atomicity is not a native-store certification.
No live provider,IPC,key input UI,network,dependency/schema/lock changes. PR2
still OPEN DRAFT,no merge/release/deploy/manual native smoke pass. Follow-up docs
only update evidence;they do not change tested source/workflow/build inputs.

## Backend2 larger batch — explicit OS adapters and HTTP/SSE

New chat/native_credentials.rs and chat/http.rs are opt-in backend modules,not
startup/IPC registration. Default UnavailableProvider and disabled send remain.
No real provider is contacted by tests,no user key is required. Earlier boundary
checkpoints above are historical;actual adapter code now exists but activation/
release gates below remain open. This batch does NOT declare Backend2 complete.

### Native credential operations

- Windows uses pinned windows-sys0.61.2 Win32 Credentials APIs directly. Fixed
  service+origin target;CredRead blob null/length validation before copy;RAII
  zeroizes bounded native blob before CredFree. CredWrite replaces one generic
  current-user/local-machine-persistent item,never delete-before-write. Owned
  write copy zeroizes on drop. Not-found read→None/delete→success;access denied/
  no-logon-session/other failures map to fixed categories,never native strings.
- Linux uses pinned secret-service6.0.0 with rt-tokio+crypto-rust,no plain-session
  feature/fallback. DH encrypted session and default collection only;check locked
  collection/item without calling unlock;duplicate matches fail corrupt. Update
  existing item in place;create only when absent;delete one matching entry. No
  collection auto-creation,other-store search,CLI/env-key/file fallback or retry.
- Linux async operation has5s deadline on a joined dedicated runtime thread;no
  detached per-operation worker. Native operations serialize per process;this
  does NOT provide cross-process exclusive ownership. Timeouts may have uncertain
  write completion;there is no automatic retry or atomic config+key transaction.
- IMPORTANT:secret-service/zbus allocates/decodes before our4096-byte validation.
  This is an application post-decode cap,NOT strict native-message preallocation
  protection. Upstream session/crypto/HTTP/native copies are not all proven wiped.
  Windows synchronous OS-call latency and unexpected Linux create/delete prompts
  are not certified by async timeout alone. These remain activation review gates.
- Secret now owns zeroize1.9.2 Zeroizing<Vec<u8>>:normal and rejected input buffers
  zeroize on drop. Temporary Bearer construction buffer also zeroizes;HeaderValue
  is sensitive-marked. No claim of locked memory,crash dump/swap protection or
  complete request-header/library-copy zeroization. Old leases remain snapshots.

### HTTP and SSE policy

- reqwest0.13.5 with explicit rustls feature/default-features=false;system trust
  verification,backend fixed HTTPS endpoint,parsed ACTUAL origin compared to lease
  before constructing authorization. No arbitrary URL/header/proxy/config input.
- Explicit no_proxy,redirect none,retry never,referer false,and no gzip/brotli/
  deflate/zstd,including defense against Cargo feature unification. No cookie jar,
  file attachments,tools,system prompts or automatic workspace content ingestion.
- Owned current-thread Tokio runtime per stream. Future creation AND polling run
  under that runtime;25ms deadline/cancel polling preserves the same in-flight
  future (no retry/restart).5s connect timeout and bounded total deadline. Caller
  must use synchronous worker context,not nest in an already-running async task.
- Raw context ≤262144bytes,input ≤65536,≤20completed history pairs;only alternating
  user/assistant messages and model/stream JSON fields. Locale validated,not
  turned into system authority. HTTP401/403→auth,429→rate_limit,3xx→protocol,
  other non200→io;body/native/URL diagnostics never become error codes. MIME must
  be text/event-stream;encoded/oversized declared body rejected.
- Decoded body wire ≤1MiB,event/unterminated line ≤65536bytes,≤4096events,text
  ≤262144bytes. SSE handles BOM,comments,CRLF/LF/CR,multiline data and fragmented
  UTF8. Exact [DONE] required;EOF or finish_reason alone never implies success.
  Reject malformed JSON/UTF8,wrong role/choice/index,tools/function calls/refusal,
  NUL,text after stop. Length finish_reason→output_limit;other non-stop reasons
  fail protocol. Strict provider-dialect subset,not arbitrary SSE compatibility.
- Request factory for tests is private cfg(test),loopback-IP-only,hard-coded fake
  key. It cannot accept a live lease/secret or become a production HTTP override.
  Real mock server tests cover request/header/body shape,UTF8/framing/status/MIME,
  redirects not followed,EOF/partial/deadline/header cancellation/body stall,
  limits and actual existing SQLite runner persistence. No external inference.
  TLS handshake/root validation on real supported desktops is still untested;
  HTTPS client configuration plus HTTP mock success is NOT that certification.

### Build/dependency evidence and remaining tests

Reviewed tagged upstream manifests/APIs for reqwest0.13.5,zeroize1.9.2,
secret-service6.0.0 and Windows credential wrapper APIs;keyring-core/windows/zbus
store crates reviewed but NOT added. Exact new direct pins in Cargo.toml;no random
binary installer/mirror,no dependency downgrade or advisory/license waiver.
Temporary read-only CI candidate resolver at92b1dc0/run48482238472 used cargo
update --workspace in a disposable copy (required checkout jobs stayed --locked).
Recovered gzip/base64 from bounded check annotations and verified SHA256
5d9e77af4d1e48c339e8927447d5685e21bdfe87b9292cfeab0b53c4abdb1ba0;
131440-byte lock,515packages versus442,no removals,all previous registry checksums
unchanged.73new graph entries are TLS/crypto/DBus/platform prerequisites,not all
runtime-loaded on both platforms. Temporary resolver removed;no extra job or
write permission remains. Required normal jobs/matrices/timeouts/lock guards kept.

Adds18 HTTP/zeroize library tests plus Linux missing-bus subprocess test,and
explicit ignored-by-default native roundtrip/locked tests. Native jobs MUST
execute roundtrip using --ignored --exact on ephemeral Windows and a dedicated
Linux dbus-run-session/Gnome-keyring with isolated XDG data/config and synthetic
stdin password;Linux then verifies locked-store failure. They are not waived or
silently treated as passing because ignored by default. No implicit developer
keychain mutation;roundtrip refuses to overwrite existing items and cleans its
synthetic entry. Frontend unit/SQL checks remain unchanged.

First source run48482430208 atf0ea49d correctly FAILED tests:Reqwest initialized
reactor-dependent send work before runtime entry. Fixed1614f6f by constructing the
future inside owned runtime,not by ignoring tests/retrying or changing pins. New
run48482878851 headless Windows/Linux and frontend PASS at time of writing;native
credential/full build/audit/package result still PENDING. This is remote Rust,
not local Cargo (still absent). Full latest-head CI/PR2 result is authoritative.

Next activation gates:strict Linux allocation/native-error/prompt review,
owned buffers versus upstream-copy hygiene,exclusive application ownership and
orphan recovery,panic/resource cleanup and active-lease revocation coordination,
then native IPC send/stop/events and UI. Installed-app smoke,SBOM/full native
notices/compliance remain mandatory before release. PR2 OPEN DRAFT,no merge,
release/deploy or real credentials/provider/send activation authorized here.

Native Windows diagnostic follow-up:run48483948159 at759feba identified a real
cross-platform MOCK server bug,not provider timeout logic:accepted Windows socket
inherited nonblocking mode,read failed WouldBlock10035,server closed and client
correctly reported Io before deadline. Fix explicitly sets the accepted fixture
socket blocking before bounded reads. No timeout expectation/retry/ignore/pin
change. Linux run completed full native tests+Secret Service roundtrip/locked,
audit,deb/AppImage/artifacts/lock guards successfully. Windows native credential
step had not run because earlier tests failed;do not mark it passed yet.

Additional pre-activation transport limit:request/header/body polling deadlines
are exercised by loopback tests,NOT proof that every OS DNS/TLS/shutdown phase is
hard-cancellable. Reqwest default DNS may use blocking resolver work;dropping the
owned Tokio runtime can wait for blocking tasks. Bounded resolver concurrency and
bounded shutdown/cancellation during DNS/TLS MUST be resolved/tested before live
registration. Do not describe current adapter as a universal end-to-end hard
real-time deadline guarantee. No live provider is wired while these gates remain.

### Larger-batch verified source outcome — d94c514/run48485497781

GitHub API verifies ALL5 SUCCESS at source d94c514cbeb0e0cf1ff465ee656face3f937143b;
watcher exited0. Headless and native Windows/Linux compile/test/doctest/fmt/strict
Clippy,locked fetch,exact cargo-deny0.22.3 version+online audit,frontend SQL23/unit13/
browser5,deb/AppImage/NSIS builds,new bundle artifacts and lock guards all PASS.
Native Windows roundtrip actually ran (not just an ignored default test). Linux
explicit isolated Secret Service roundtrip AND locked-store tests also ran and
passed;Linux default missing-bus subprocess test passed.18 HTTP/zeroize library
tests plus existing60chat and4compile-fail doctests run under real Cargo. Tests
use synthetic credentials and local HTTP only,not external inference.

Observed job times (not a performance guarantee):

- frontend: 1m16s
- native (windows-2022, nsis): 15m05s
- native (ubuntu-24.04, deb,appimage): 4m37s
- Rust backend (no desktop libraries) (windows-2022): 3m11s
- Rust backend (no desktop libraries) (ubuntu-24.04): 0m51s

Identified failures were fixed,not ignored:Tokio send-future creation placement,
then Windows mock accepted-socket nonblocking inheritance. All assertions/timeout
expectations retained. Temporary resolver is gone;native-test diagnostic wrapper
preserves original exit code with bounded escaped failure text. No release or
activation entitlement follows from these passing tests. Linux preallocation,
DNS/TLS cancellation/teardown,upstream-copy hygiene,prompt/latency/uncertain write
review and owned recovery/revocation/IPC gates ABOVE REMAIN OPEN.
PR2 stays OPEN DRAFT,send disabled,manual installed-native smoke not passed.
Evidence follow-up edits only existing docs/README,not tested source/lock/workflow.

## Caller cancellation/teardown follow-up — fixed worker isolation

This section supersedes the earlier per-stream runtime ownership description.
Push first confirmed be01290 already on origin,then source b7dcab2 refactors HTTP
transport;no new dependency/manifest/lock/workflow/IPC/UI change.

- Production has ONE process-wide pool initialized once:4fixed worker slots.
  Atomic admission only to an idle slot,one bounded handoff,no waiting-job queue
  behind busy workers. All slots busy/stuck→provider_unavailable,not a new thread,
  silent retry,fallback request or early capacity recycle. Failed initialization
  is cached fail-closed,not repeatedly spawning workers.
- Client/TLS initialization now occurs on worker too,not new()/caller. Request
  runtime,system DNS/platform work,body streaming and Runtime::drop remain inside
  that worker. Tokio blocking helpers capped2per runtime. A stuck operation or
  destructor HOLDS its slot until actual return;no replacement workers are spawned.
- Caller stream owns ONLY bounded4-frame receiver and abandon flag,not a runtime,
  socket or JoinHandle. recv_timeout checks original Control before/after every
  ≤25ms wait. Drop is an atomic abandon signal+receiver drop,never a worker join.
  Producer backpressure also checks original deadline and per-producer abandon.
- Success/drop MUST NOT cancel shared turn Control:normal Done stays completed.
  Cancellation only abandons this producer;disconnect/panic/error/out-of-order
  readiness cannot be interpreted as Done. Request parsing/origin binding,
  TLS verification,no proxy/redirect/retry/decompression and wire limits retained.
- The sync Provider API still blocks its invoking thread while awaiting frames;
  future native IPC must invoke it on appropriate workers,not stall the UI loop.
  It can now be called/dropped inside a Tokio context without nested-runtime-drop
  panic,but that is not a claim that the API became asynchronous.

Adds10 real Rust regressions:fixed saturation/no queued retry,blocked client/TLS-
like initialization,actual Tokio teardown awaiting a blocked spawn_blocking task,
caller deadline/cancel/nonjoining Drop,backpressure,shared-Control success,
panic/reuse of SAME worker thread,disconnect/frame order and actual HTTP invoked/
dropped in async caller. Blocking gates are deterministic fault injection,not
claims of an external DNS/TLS-server fault test. Private test-only isolated pools
avoid parallel test interference;production pool sizing/routing is not configurable
from IPC,environment,model or persisted config.

Result:source b7dcab225cc2a13f7490f15a6377f28ae1b62568/run48491255701 ALL5 SUCCESS,
API verified+watcher exit0. Real Windows/Linux headless/native cargo tests include
28HTTP/worker/zeroize unit tests (18earlier+10new),60chat,4compile-fail doctests,
plus Linux missing-bus and explicit native-store roundtrip/locked tests. Canonical
fmt,strict Clippy,locked fetch/versioned cargo-deny+fresh audit,SQL23/frontend13/
browser5,new deb/AppImage/NSIS packages/artifacts/lock guards all PASS.
Local SQL23/frontend13/lint/typecheck/format/diff also PASS,not local Cargo.
Observed job times (not guaranteed future performance):

- native (windows-2022, nsis): 5m16s
- Rust backend (no desktop libraries) (ubuntu-24.04): 0m46s
- frontend: 0m47s
- Rust backend (no desktop libraries) (windows-2022): 2m10s
- native (ubuntu-24.04, deb,appimage): 4m57s

Scope closure:USER-VISIBLE wait/drop and process-level worker admission are now
bounded even while a simulated native operation/actual runtime shutdown cannot
progress. This does NOT forcibly kill an OS resolver/TLS primitive,undo an already
sent remote request,guarantee immediate wire abort or revoke old keys. Native work
and its secret-bearing copies may outlive the caller IN A RETAINED FIXED SLOT.
Saturation deliberately reduces availability until those operations finish.
Real OS DNS/TLS fault coverage,app shutdown/drain policy and upstream library/native
thread/copy hygiene still need review. Linux DBus preallocation/native store
prompt/latency,exclusive application ownership/recovery/revocation and native
send/stop/events remain activation gates. No startup registration/send activation,
merge/release/deploy or installed-app smoke pass. PR2 stays OPEN DRAFT.
Cargo.lock SHA256 unchanged:
5d9e77af4d1e48c339e8927447d5685e21bdfe87b9292cfeab0b53c4abdb1ba0.

## R13 renderer integration — metadata and local session commands only

The renderer now consumes the already-registered provider metadata and session
commands. Native Rust/ACL/schema/adapter construction are unchanged in this batch.

| UI operation                      | Existing native command | Authority / limit                                                                         |
| --------------------------------- | ----------------------- | ----------------------------------------------------------------------------------------- |
| Read local provider policy/config | `provider_status`       | No credential/keychain or network readiness claim                                         |
| Save preset/model                 | `set_provider_config`   | Backend validates fixed preset/model; Coordinator mutation/revocation semantics retained  |
| Clear metadata                    | `clear_provider_config` | Does not call delete-key or claim credential deletion                                     |
| Create local session              | `create_session`        | Renderer explicitly passes `read_only`, validated title/locale and project ID or null     |
| Browse scoped sessions            | `list_sessions`         | Null means projectless, not all projects; native pages of 50, UI caps at 250 rows         |
| Read stored text turns            | `list_turns`            | Native pages up to 20 / 1 MiB; UI continues by ordinal and caps at 200 turns / 2 MiB text |

All new frontend errors use the existing safe code vocabulary; no raw native
error or stored provider error string is printed. History content is React text,
not HTML/Markdown execution. No secret entry field or custom URL/header control
was introduced. No start/stop/poll/ack invocation is added to the renderer yet.
`liveEnabled` is displayed only as backend construction policy, never permission
to send or proof of a working key/model. DisabledTransport and
UnavailableCredentialStore remain the actual production constructors.

Tests use IPC-contract mocks plus explicitly labelled in-memory development
fixtures and existing production SQL tests. They do not certify installed-app
IPC/keychain/persistence/network operation. The UI/integration slice is complete;
secure credential activation and live Send/stream/Stop integration are not.

## R15 — explicit ownership lease release

Investigated CI48546438641 Linux headless failure at chat.rs:2088: immediate
reopen after dropping an idle exclusive runtime returned `busy`. The unchanged
R14 source passes headless Linux/Windows in CI48548215514, so a fresh pass alone
is not evidence the intermittent issue is fixed.

Locally reproduced one matching OS mechanism on Linux: a forked child inherits
an open-file description until exec; close-only release in the parent can leave
its flock alive until that inherited descriptor closes. CLOEXEC does not eliminate
the pre-exec interval. A controlled child waiting on a pipe yielded BUSY after
parent close, but immediate reacquisition after explicit unlock. This confirms
the mechanism, not the exact scheduling/process responsible in the earlier run.

Replaced Arc<File> ownership with an independent Arc<OwnershipLock>. Only the
last process-local lease explicitly unlocks, then closes the file. RuntimeInner,
worker Controls, retained handles and detached native/HTTP Controls keep the same
lease lifetime; shutdown/cancel never unlock early. The wrapper is installed
immediately after acquisition, before storage open/migration/recovery, so error
paths also explicitly release. Unlock failure still falls back to descriptor
close; no claim of infallible release or forced termination. The sidecar is never
unlinked/recreated and acquisition remains nonblocking/fail-closed. These are
cooperative locks in a trusted local directory, not a hostile-filesystem sandbox.
Raw post-fork Rust execution/destructors in child processes are not supported.

Added two deterministic Rust unit regressions (no sleeps, retry or raw fork):
keep a try_clone descriptor open to model the shared file description; verify
exclusive reacquisition after last lease drop for shared/exclusive owners, and
verify cancellation/public owner drop does not unlock while a cloned Control
still retains the lease. Existing real-child exclusion/crash recovery and
noncooperating-worker tests remain unchanged. Local Cargo is absent; WASM rustfmt
is only preparatory formatting, not canonical Cargo/test/Clippy validation.
At source a4460b2, CI48548984213 headless Linux/Windows pass, including canonical
fmt, the full tests with both new regressions, strict Clippy and lockfile guards.
Native Linux passes tests, isolated Secret Service lifecycle, strict Clippy, audit
and deb/AppImage packaging. Native Windows also passes headless/native tests, ephemeral credential lifecycle,
strict Clippy, pinned audit-tool build, dependency audit, NSIS packaging, artifact
uploads and lock guards. **All five jobs in CI48548984213 are SUCCESS** at source
a4460b2; this documents that exact source, not a later documentation-only run.
Local build/typecheck/lint/format,
unit29/browser23/SQL23/diff pass. No local Rust test pass is claimed.
Credential entry, transport activation, streaming UI and
installed-native/manual/compliance release gates remain unfinished. No new IPC,
activation, dependency, schema, merge, release or deploy.

## R16 — renderer turn lifecycle and bounded recovery metadata

Completed a vertical backend/renderer integration slice, retaining and reviewing
the existing unfinished workspace draft rather than replacing it. Existing
`start_turn`, `poll_turn`, `stop_turn`, `acknowledge_turn` commands now have typed
bridge methods and a renderer lifecycle hook. Added only `pending_turns` to the
native command manifest/handler and existing local-main-window turn ACL. The
coordinator returns at most four pending ticket IDs (including finished-unacked),
sorted deterministically; discovery never reads credentials, drains events,
acknowledges results or releases a worker. Rust tests check live/completed discovery,
bounds, credential-read counts and non-consuming results. Policy remains backend
owned; no credential argument, custom endpoint or activation IPC was added.

Renderer sends require an explicit click, a selected session, valid <=64 KiB
nonblank/NUL-free UTF-8 input, native environment, no unresolved renderer ticket
and a fresh backend-policy read. Construction `liveEnabled` permits an attempt,
NOT proof of key/model/network readiness. Production remains DisabledTransport +
UnavailableCredentialStore; preview sending remains unavailable and never invents
responses. Clear only the submitted draft if it has not changed while awaiting
admission. One renderer turn is monitored at a time, even though backend admission
remains independently bounded. No renderer HTTP or automatic prompt retry.

Polling is sequential (120 ms between replies), at most 32 events/reply and
256 KiB rendered output; foreign/duplicate event IDs/sequences are ignored. A
terminal event is NOT completion. Only the bounded authoritative persisted result
can replace partial text and be acknowledged. Poll/ack failures preserve the
ticket; explicit resume retries monitoring/ack, never start. Stop requests cancel
but retain the ticket until actual completion. Late Stop errors cannot affect a
new turn. Unmount requests Stop without claiming the worker is drained; uncertain
start replies trigger discovery instead of resend. Native renderer remount discovers
pending tickets and handles them sequentially, including completed-but-unacked
ones. Discovery failure blocks new admission until explicitly retried. This is
renderer reload recovery, NOT durable restoration of in-memory tickets across an
app/backend process restart (existing owned startup handles orphaned DB rows).

Stored/live text is rendered literally, with safe localized errors. Current-turn
content is isolated to its session; recovery errors remain actionable from the
composer even when another session/file is displayed. Completed turns merge into
history without being overwritten by an older in-flight page. History pagination
uses its own returned-ordinal cursor so a newly completed later turn never skips
unread pages; sorting/dedup and 200-turn/2 MiB display caps remain enforced.

Local build/typecheck/lint/format/diff, unit44/browser25/SQL23/licenses pass. New
browser lifecycle tests inject synthetic native IPC at 900/1568px and check
partial/result/Stop/retry/session isolation, plain-text rendering, draft/baseline
and Axe; they do not certify native IPC, network, model or keychain access. Rust
changes are prepared with WASM rustfmt only; canonical fmt/full Rust tests/strict
Clippy/platform packaging still require CI for this source (Cargo absent locally).

Still NOT complete: secure credential input/native allocation/prompt/latency and
uncertain-write gates, Windows directory ACL review, explicit live activation,
real provider verification, installed-app end-to-end send/stream/Stop/manual smoke,
full coding tools/terminal and release compliance. No merge/release/deploy.

R16 verification update: source **cec9702**, run **48557221099**, **all five jobs
SUCCESS**. Both Windows/Linux headless canonical fmt/full tests/strict Clippy and
lock guards pass. Both native jobs pass tests, isolated OS credential lifecycle,
strict Clippy, dependency audit, deb/AppImage or NSIS packaging, artifact uploads
and lock guards; frontend also passes its full suite. This supersedes the
publication-time pending status above for that exact feature source. A later
documentation-only commit has its own CI; it is not the source of this evidence.
Installed-native IPC/manual/live/security/compliance gates remain unperformed.

## R17 — Windows write/delete-only credential management + Settings

This is a management-only vertical slice, NOT activation of live inference.
Desktop now constructs Coordinator<ManagementCredentialStore, DisabledTransport>.
The management wrapper rejects every read on every platform, even if a future
factory were enabled accidentally. Only Windows permits replace/delete through
existing CredWriteW/CredDeleteW; Linux/other systems fail credential_unavailable
without touching Secret Service. The full OsCredentialStore remains a separate
trusted/test adapter; it is not installed for inference. Linux DBus preallocation,
prompt/uncertain-operation and latency review is deliberately not bypassed.

Added credential_policy (constant capability/limit/backend, no presence/read),
replace_provider_key(preset,key), delete_provider_key(preset) to the build manifest,
registered commands and a separate local-main-window credential-management ACL.
No remote origin, read-secret, endpoint or activation command. Presets are parsed
through the backend enum, never URLs. Input is consumed immediately into the
zeroizing Secret before preset parsing/service access, with a 1..2560-byte visible
ASCII/no-whitespace bound matching the Windows generic-credential cap. Invalid,
closed, busy and failed paths drop the owned Secret; no raw key/error diagnostics.
Tauri/JSON/webview/JS copies and preallocation are NOT guaranteed scrubbed/bounded.

Writes/deletes use existing coordinator try-lock/mutation policy: block admission,
revoke leases/epoch and cancel active controls before one OS attempt. No automatic
retry or keychain+SQLite transaction. Failures remain uncertain/fail-closed;
explicit successful metadata/management mutation follows the existing policy.
No workspace-wide mutex, secret SQLite/browser persistence, env or file fallback.
Windows synchronous OS-call latency remains unbounded; async spawn_blocking and
single coordinator admission do not force OS cancellation/termination. Windows
app-data ACL/manual/native-security release gates remain open.

Provider & Model now contains a preset-scoped password field and explicit save,
discard and two-stage delete. The field is uncontrolled (no key React state),
ASCII/length validated, and cleared on submit, close, section/provider switch,
unmount or error. Request capability is revalidated before reading/sending the
field; late capability replies after close cannot send. Metadata controls are
disabled during a management operation, and provider status is invalidated before
mutation. Key operations do not change model config or session history. UI success
states OS acknowledgment only, never presence/verification/live readiness. Failure
uses safe categories and warns of uncertainty/no auto-retry. No key readback,
preview key storage or browser-side provider HTTP. Input remains disabled in Linux
and preview; opening settings only reads capability, never the OS store.

Local validation: build/typecheck/lint/format/diff, 50 unit, 29 Chromium browser,
SQL23 and runtime-license inventory pass. New component/bridge tests cover limits,
concurrency, failure/uncertain output, confirmation, revoked capability and close
races. Four synthetic native-IPC browser tests exercise ID/EN at 900/1568px, input
clearing, preset isolation, safe failure, deletion, Linux gate, disabled Send,
no remote requests and Axe. They do not touch real user keychains or prove Tauri
installed IPC. Rust tests add policy/read rejection/limits and coordinator
management-without-transport/no-key-in-SQLite coverage. The existing explicitly
isolated Windows native lifecycle test now exercises the management wrapper too.
Canonical Rust tests/fmt/Clippy, native lifecycle/audit/packages require CI for this
source; local Cargo remains absent (WASM formatting is preparatory only).

Still incomplete: Linux management gates, credential read/inference activation,
real provider verification, installed-native send/stream/Stop/manual smoke, Windows
ACL and remaining security/copy/latency/release compliance. No merge/release/deploy.

R17 CI evidence: **354e22f / CI48560580922 ALL5 SUCCESS**, including both
headless canonical fmt/full tests/strict Clippy, frontend and both native platform
jobs (isolated OS lifecycle, Clippy, audit, packages/artifacts and lock guards).
The Windows lifecycle test actually executes management-wrapper replace/delete
and verifies full-store values in the isolated runner; this is not installed-app
Tauri IPC or real-provider evidence. A subsequent CSS-only password-field styling
correction (shared model-input styling) and documentation update have separate CI.
After that styling correction, build/format/diff and the four credential browser
contracts pass locally; the full 29 browser tests already passed on feature source.
Native/Rust functionality is unchanged by the CSS/docs follow-up.

### R18 pre-merge audit remediation

The whole-PR review retains the fail-closed production policy and outstanding
activation/release limitations above. Exact-head e078479/CI48561837486 failed
Ubuntu native in a test listener requiring acceptance before a 100ms timeout;
frontend, both headless lanes and Windows native passed. The test-only correction
permits expiry before connection, explicitly covers that case, and synchronizes
cancellation/revocation after full request receipt. Listener/reads/coordination
remain bounded; <900ms checks and product transport/deadlines are unchanged.
Body-stall timing excludes header setup. No ignored test/retry/bypass.

Credential discard now handles invalid nonempty input with a frontend regression.
Local unit51/browser29/SQL23/build/typecheck/lint/format/diff/licenses pass;
canonical Rust fmt/tests/Clippy/native evidence must come from final-head CI.
PR2 records the final checks/merge result. Screenshots and honest synthetic labels
are linked in progress.md. Merge authorization is not live activation or release
authorization; installed-native smoke remains mandatory before release.

### R19 — explicit provider model catalog

`fetch_provider_models(preset)` is registered in the local-main capability,
build manifest and invoke handler. Only fixed OpenAI/DeepSeek presets are accepted;
no key, URL, headers, timeout, path, model or activation flag enters this command.
The saved Windows key is resolved backend-side with a separate default-deny
`read_for_models` store permission, never the inference `read()` path. Windows
CredRead bounds/null checks and zeroizing ownership are reused; Linux returns
unavailable before native access. No plaintext/env/browser/SQLite fallback.

Explicit GET only to `https://api.openai.com/v1/models` or
`https://api.deepseek.com/v1/models`; no conversation payload. The client disables
proxies, redirects, retries, referer and decompression and uses sensitive auth
headers. The request shares the four-slot HTTP pool; native read/client/DNS/TLS/
runtime teardown stay on that worker. Each coordinator allows one catalog job
until actual exit, including after a caller's 15-second deadline. Controls retain
epoch/shutdown/ownership; key/config mutations revoke old jobs, and shutdown/Stop
never wait for an OS read. A stuck OS read may retain a slot/management gate;
there is no forced native cancellation or universal latency/copy certification.

Only application/json without content-encoding is accepted. Accumulation is
limited to 1 MiB, up to 1024 catalog rows, valid model IDs <=128 bytes; output is
sorted/deduplicated. Unsupported IDs are omitted, malformed shapes rejected.
401/403,429,redirect,network/protocol/size failures map to stable codes, never raw
response bodies. No persistence, automatic retry, automatic selection, model
capability claim or inference activation. Catalog endpoints can list non-chat
models; fetching one is not proof that chat/tools are supported or billable
inference will succeed. Actual provider access/manual installed-app validation
is not claimed: loopback tests and synthetic IPC only; this workspace cannot
reach provider hosts and no user API key was used.

UI labels are API Key/Save API Key/Delete API Key in both locales; flow is
Provider → API Key → Fetch models → select or enter Model ID → explicitly save.
Key save != catalog success != live readiness. Empty/loading/auth/error states,
fresh capability checks, single-request admission, safe errors, stale unmount/
provider/key-generation guards and manual model-ID fallback are covered.

Local evidence: unit57/browser29/SQL23, build/typecheck/lint/format/diff/licenses
and npm audit (zero vulnerabilities) pass. Rust canonical fmt/tests/strict Clippy,
isolated native catalog read, audit and packages await this follow-up's CI.
Four R19 ID/EN screenshots uploaded to existing Drive trulek-ss (progress.md).

R19 feature-source verification: **f0e6f98 / CI48572573097 ALL5 SUCCESS**.
Exact SHA and required native tests, Windows catalog-read lifecycle with inference
read still rejected, Linux isolated lifecycle, audits, packages/artifacts and
lock guards verified through the API; watcher exit0. Canonical Rust fmt/tests/
strict Clippy pass. Final audit corrected one remaining Indonesian auth error
label to “API key”; no Rust/transport behavior changed. The label/docs follow-up
requires its own exact-head CI before merge; PR3 records that final result.

## Experimental project `read_file` tool boundary

`chat::workspace_tool::ReadTool` is a backend-only prototype, not an IPC command
or a live provider feature. A trusted caller supplies a stored read-only session,
its approved root map, and the turn control. The normalized mock request accepts
only `{"name":"read_file","arguments":{"path":"README.md"}}`. It cannot select
a project, session, or root. There is one attempt per tool instance, an 8 KiB
request bound, and a 16 KiB UTF-8 file bound enforced by the existing relative
workspace reader. Cancellation is checked before and after the read; this is
not an OS-level interrupt for a blocked filesystem operation.

Common sensitive names are refused as a precaution, not secret detection.
The tool validates the relative path before invoking a host-owned approval
callback. It does not open the file until that callback approves the path.
Denial consumes the single attempt; cancellation or timeout during the
callback wins over approval. A future live caller still needs a user-facing
prompt that discloses the destination provider. The callback is synchronous
and must not block a UI thread or wait indefinitely. Returned text is
untrusted data: do not feed it into system instructions or let it authorize
another action. The provider text transport still does not parse model tool calls.

Headless integration cases are in `src-tauri/tests/workspace_tool.rs`. Run with
`cargo test --manifest-path src-tauri/Cargo.toml --no-default-features --locked --test workspace_tool`.

### Desktop Send with a reviewed project file

The existing `start_turn` command accepts an optional `projectFile` snapshot
separately from user text. The desktop service reloads the stored session,
checks its project and approved root, and re-reads at most 16 KiB of UTF-8.
On content drift it returns `file_changed` before calling the chat coordinator;
the renderer preserves the draft and staged attachment. An accepted prompt
uses the verified snapshot as untrusted user data. Normal text sends and the
simulated model tool/diff flow are unchanged. This is explicit file attachment,
not model-directed filesystem access. Rust tests require the pinned toolchain.
