> Gerbang aplikasi **terpasang** Windows/Linux: [checklist smoke desktop](desktop-smoke.md). Belum dijalankan pada batch peningkatan ini; checklist dan bukti historis di bawah tidak menggantikannya.

# Slice 1 acceptance checklist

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

Date: 2026-12-09. See [progress](progress.md) for actual results. A checked frontend item does not certify the native backend.

## Current Backend2 checkpoint — draft PR2, headless verified

### Current desktop coordinator / native polling batch

- [x] Desktop takes owned coordinator BEFORE any app Storage connection/migration/recovery;safe initialization error/no fallback;ExitRequested/Exit cancellation hook.
- [x] Unix private app-owned data path0700;final symlink/reparse/non-directory rejection;native path tests1Windows/2Linux. Windows inherited ACL/ancestor/local-FS review remains below.
- [x] Serialized config/key admission,pre-mutation epoch/vault revocation+cancel,failed mutation blocks until explicit success;stop/poll/shutdown bypass native-operation gate;detached shutdown token tested.
- [x] Register provider metadata/start/stop/poll/ack native handlers+build manifest+local-main ACL. No secret/URL/path/provider/timeout/activation IPC argument.
- [x] Production fixed DisabledTransport+UnavailableCredentialStore rejects start BEFORE key/input/ticket;UI unchanged/send disabled.
- [x] Bound tickets4 including completed-unacked,queue64,poll32;actual result cached/ID-scoped ack;overflow cancels,no per-turn forwarder threads.
- [x] Source5e271dd/CI48513368760 ALL5 SUCCESS,API exact-head/required native steps+watcher0:87chat(14new),32HTTP/worker/zeroize,4doctests,native tests/Clippy/audit/packages/artifacts/lock guards.
- [x] Initial Windows overflow fixture failure recorded;align NEW write-heavy fixture with existing90s/120s budget,retain cancelled/completed assertions,queue/product deadlines/existing latency tests;not ignored or retried.
- [ ] Actual installed-app IPC/two-instance/startup-recovery/exit/platform smoke and Windows ACL/ancestor/local-FS policy review. Native compile/static ACL checks are not invocation E2E.
- [ ] Install live OS-key/HTTP only AFTER native allocation/latency/copy/diagnostic gates;no config/flag bypass. UI send remains disabled.

### Earlier verified owned recovery / scoped revocation batch

- [x] Implement exclusive open_owned before migration/recovery,shared non-recovering legacy open;real process-lock conflict and abrupt child-exit recovery tested.
- [x] Keep ownership through actual turn/transport Control lifetime,including noncooperating workers,shutdown and runtime Drop;no early release on acknowledgment.
- [x] Atomic recovery/rollback preserves partial+completed history;global recovery made crate-private;unsafe sidecar/normal canonical aliases tested under trusted local-directory precondition.
- [x] Close admission on shutdown without join;ordinary provider/stream/drop/sink panics return fixed acknowledgment with targeted cleanup,no false completion.
- [x] Same-vault mutation invalidates old lease/HTTP generation before native attempt,even failures;explicit revoke_all supports future config orchestration. Fresh reads observe native state,no retry.
- [x] Source fe81e4d/run48495004091 ALL5 SUCCESS,API exact-head/required native steps+watcher0:73chat,32HTTP/worker/zeroize,4doctests,native stores/audit/Clippy/packages/artifacts/lock guards.17new tests.
- [x] Startup/coordinator wiring implemented and tested above;cooperative local ownership still not raw SQLite/hostile-filesystem/network-FS/hardlink protection or global cross-vault revocation.
- [ ] Certify secret-safe panic hook,abort/double-panic/spawn faults,native latency/copy/OS fault/drain gates. Ordinary catch_unwind is NOT that certification.
- [x] Native start/stop/poll/ack implementation+ACL compile/static checks above,with disabled transport.
- [ ] Actual invocation/platform E2E and UI/live-provider integration;send stays disabled.

### Previously verified transport worker follow-up

- [x] Push-first check:origin already at be01290 before continuing,same branch retained.
- [x] Implement fixed4-slot transport pool,no waiting queue/replacement workers;caller owns no runtime/join handle,bounded4-frame backpressure.
- [x] Add10 regressions including actual runtime teardown blocked on native-like work,deadline/cancel/drop/saturation/async-caller/panic semantics.
- [x] b7dcab2/run48491255701 ALL5 SUCCESS:28HTTP/worker/zeroize,60chat+4doctests,native stores/audit/Clippy/packages/artifacts/lock guards.
- [ ] Certify app shutdown/drain,real OS DNS/TLS fault paths/native primitive latency and upstream-copy hygiene;fixed caller isolation is NOT forced OS termination.

### Larger batch — adapter source exists,activation still blocked

- [x] Implement explicit Windows credential APIs/Linux DH Secret Service adapter and owned-buffer zeroization;not startup registered.
- [x] Implement fixed-origin bounded HTTP/SSE with no proxy/redirect/retry/decompression and real loopback fault/deadline/cancel tests.
- [x] Recover genuine isolated-CI Cargo.lock candidate by checked SHA;remove temporary resolver;required gates stay locked/read-only.
- [x] New-source headless Windows/Linux+frontend pass at1614f6f/run48482878851 after fixing runtime-init failure,not skipping tests.
- [x] Source d94c514/run48485497781 ALL5 SUCCESS:actual native Windows credential roundtrip,Linux DH Secret Service roundtrip+locked test,18HTTP/zeroize tests,60chat+4doctests,fmts/strictClippy/locked audit/packages/artifacts/lock guards. Activation gates below remain unchecked.
- [ ] Strict Linux DBus preallocation bound,native prompt/error/latency and all upstream-copy hygiene review before activation.
- [x] Caller deadline/drop and resource admission isolated from DNS/TLS/runtime stalls;actual blocked-runtime regression b7dcab2 PASS.
- [ ] Remaining real OS/native shutdown/drain/copy/latency review and recovery/IPC gates before activation.

### Earlier credential boundary checkpoint

- [x] Implement injected credential boundary and fixed provider-origin identities,without fallback/adapter registration.
- [x] Add18 regression tests (60chat total) and4 compile-fail doctests for secret/lease non-Clone/non-Serialize;real Windows/Linux headless/native CI48479753028 at d5d0936 PASS.
- [x] Local SQL23/frontend13/lint/typecheck/format/diff pass;not local Rust execution.
- [x] Credential-boundary source d5d0936/run48479753028 ALL5 SUCCESS:real Rust tests/doctests/fmt/strict Clippy,locked audit,native Linux/Windows bundles/artifacts/lock guards. This does not check off native credential-store integration.
- [ ] Native OS-store adapters+buffer zeroization+bounded native reads+atomic update guarantees and native-store tests (mock boundary is NOT completion).

- [x] User selects option1:continue using actual CI while official local downloads are blocked.
- [x] Add bounded OS/image/compiler/lock/lane caches and exact-version isolated audit-tool cache;keep all mandatory checks.
- [x] Locally parse YAML/check all Bash syntax,compare mandatory gates and test version/failure guards with synthetic executables (NOT Rust execution).
- [x] Observe cold population and same-commit warm rerun:48475073112 attempts1+2 ALL5 SUCCESS. Native/Linux-headless exact build hits,both native tool hits;Windows-headless miss passed normally. Measured times/limits recorded,not a universal speed guarantee.

- [ ] Install pinned Rust/Cargo locally and run local core/fmt/Clippy: official download hosts currently fail curl35 SSL_ERROR_SYSCALL;no offline apt package available. This does not invalidate passed remote CI or certify local execution. See backend.md setup evidence.

Backend1 PR1 merged192ceb5;final PR CI48401213491 and main pushCI48403561616 passed.
The historical audit checklists below remain evidence,not a statement that PR1 is
still open. User decision keeps manual native smoke mandatory before release.

- [x] Implement bounded provider/model metadata in existing production modules.
- [x] Add atomic SQLite metadata write,one-statement revalidated read,scoped clear.
- [x] Add5 real-type/store regression tests in existing Rust chat.rs (42total).
- [x] Existing SQL23/frontend13/lint/typecheck/format/diff plus actual embedded config SQL smoke pass locally.
- [x] New-source CI48469939056 at f8f73bb headless Linux+Windows:42chat,canonical fmt,strict Clippy and lock guard PASS (local Cargo still absent).
- [x] Draft PR2 published after ancestry-only main synchronization;8existing-file delta after CI install diagnostics (initially7).
- [x] Historical metadata/cache validation reached ALL5 SUCCESS at a4f6d64/run48477022128. Earlier1727de1 tool-install root cause remains unknown;new credential-boundary source requires its own CI evidence above.
- [x] User approval for Backend2 commit/push/draftPR2 and main synchronization on same branch (not PR2 merge).
- [x] Implement explicit Windows/Linux OS-store adapters,no app plaintext fallback;ephemeral native roundtrip/locked CI verified d94c514. Production registration and strict native-read/prompt/hygiene gates remain open above.
- [x] Implement HTTP/SSE byte/event/context limits and real loopback fault/header-body deadline/cancel tests;d94c514 all5 CI PASS.
- [ ] Certify remaining OS shutdown/drain/native-store allocation/latency and upstream-copy gates before production;caller worker isolation is verified separately above.
- [x] Owned headless restart recovery and ordinary worker panic acknowledgment verified separately above.
- [ ] Desktop-wide ownership/config revocation coordination and secret-safe panic/resource/native-IPC integration gates.
- [ ] Native send/stop/events integration,then UI enablement/platform tests.

The earlier metadata slice did not accept/store credentials or grant network I/O.
The new credential boundary accepts owned secret bytes in trusted Rust only;no native
adapter startup/IPC registration exists yet. Explicit native+HTTP adapter source now
exists;see larger-batch status above,not the historical checkpoint.
Fixed presets only;custom-origin support not yet implemented. Model metadata is
plaintext local data,not an encrypted vault. No new IPC/schema/UI;larger batch
adds pinned dependencies and reviewed Cargo.lock as recorded in backend.md.
Draft PR2 is OPEN after authorized publication. Its headless new-code tests and frontend passed in CI48469939056;native/latest docs HEAD follow live checks. Backend2 remains INCOMPLETE;no PR2 merge/release permission.

## Current publication / audit gate

[PR1](https://github.com/wah-anggaaa/trulek-agent/pull/1). Source audit is complete
for the bounded Backend1 foundation, with medium A1 and documentation A2 fixed.
[Post-fix run48397203925](https://github.com/wah-anggaaa/trulek-agent/actions/runs/48397203925)
at11e5bca passed all five required jobs. Final documentation HEAD must also pass
its own CI before the authorized merge. The live PR records actual merge status.

- [x] Review runner/provider/lifecycle/store/SQL/workspace/ACL/CSP/frontend/CI boundaries.
- [x] Reproduce SQLite NULL/CHECK bug; f069fbc adds transactional schema3 upgrade.
- [x] Add3 rusqlite regressions (37 chat total), expand SQL null cases and add2 SQL upgrade tests.
- [x] Run SQL23/23 locally; frontend13/browser5, lint, typecheck, build, licenses and npm audit pass.
- [x] Genuine Cargo.lock committed; bootstrap removed; locked-only commands/lock guard.
- [x] Observe post-audit-fix Rust/platform/frontend CI: all5 success at11e5bca.
- [x] User explicitly selects “Merge fondasi; smoke wajib sebelum rilis”.
- [ ] Final documentation HEAD CI green (live PR checks authoritative before merge).
- [ ] Native/manual install-launch-IPC-picker-restart and accessibility smoke: **DEFERRED BY USER TO BEFORE RELEASE**, NOT PASSED.
- [ ] Native artifact SBOM/notices/compliance before distribution; no release authorized.

### Explicit gate decision — 2026-12-09

After being told the precise missing native/manual checks and that green bundles
do not prove manual operation, the user chose “Merge fondasi; smoke wajib sebelum
rilis”. This authorizes merging only the audited foundation after final checks;
it does not certify smoke, permit a release, activate send/provider/credentials,
or waive manual checks altogether. This explicit decision supersedes earlier
checkpoints below that made all manual smoke a pre-merge blocker. Preserve the
unchecked manual checklist as a mandatory pre-release acceptance gate. Existing
panic/ownership/secret/HTTP/IPC gates remain before live Backend2 integration.

Schema3 rejects cancelled/interrupted with NULL code. Valid schema2 rows upgrade
without changing contents; invalid rows roll back, never silently reset/repaired.
User-entered/partial chat text is plaintext SQLite data, not an encrypted vault.
See backend.md for the audit finding, exact limits and evidence.

The sections below include historical source checkpoints. Their old unrun counts,
no-PR statements and lock retrieval blockers are superseded by this section and
the current PR checks, NOT by silently marking manual/native items complete.

## Implemented frontend checks

- [x] React tests: bridge consumers open/read and escape untrusted text as text.
- [x] Cancelled folder selection keeps the current project.
- [x] Safe localized errors; raw OS messages/secrets never rendered.
- [x] Last-project restoration invokes native activation through the bridge contract.
- [x] Language switches only after persistence acknowledgment; a storage error preserves the prior language.
- [x] Locale dictionaries have identical, non-empty keys.
- [x] Plain browser mode does not pretend native folder access is available.
- [x] Browser fixture tests: explicit sample selection/cancel, folder up/navigation, filtering, reading, binary error, recovery, collapsed navigation.
- [x] Axe WCAG A/AA checks of empty/reader states in both languages; these are automated checks, not a complete accessibility certification.
- [x] Fonts/assets load locally; fixture E2E detects non-local requests.

## Historical foundation checkpoint — native tests initially pending

- [ ] Compile/resolve with pinned Rust/Tauri and review the generated Cargo.lock.
- [ ] Core Rust tests for relative paths/absolute paths/traversal/ADS/separators, bounded UTF-8, binary, missing file, non-file, empty text, directory size limits.
- [ ] Unix symlink, FIFO and normal-user permission-denied fixtures. Root-only permission bypass must be reported when applicable.
- [ ] Windows junction fixture; test absolute/UNC and reserved device names on Windows.
- [ ] SQLite schema v1 round-trip/reopen/locale/recency and rejection of future schemas without modifying their tables.
- [ ] Clippy, canonical cargo fmt, cargo-deny, full native build.
- [ ] Review all Rust dependencies/native platform libraries and create distribution notices/SBOM.

## Native/manual Windows and Linux checks — NOT executed

Use a disposable, non-sensitive workspace, never the user's real private files.

1. Open Tauri desktop; confirm no web-preview banner and correct locale.
2. Native folder picker opens on user action; cancel with no active folder, then cancel while a project/file is active. State must remain unchanged.
3. Read a UTF-8 file (including Indonesian text), navigate a directory, go up, filter, refresh. Empty directory and empty file must be clear.
4. Attempt missing/binary/oversized/unreadable file and symlink/junction outside root. Confirm bounded, localized errors and no leaked contents/OS diagnostics.
5. Repeatedly open projects; only 20 recent entries, stable ID for the same canonical path.
6. Change language, fully quit, restart; project list/language/last workspace restore. No previous file contents are persisted.
7. Rename/remove a stored project while the app is closed; startup errors visibly, no crash; choose another folder to recover.
8. Simulate an unwritable app data directory and a future database schema in a temporary profile; no silent reset or overwrite.
9. Verify native IPC grants only listed commands in the local main window; arbitrary root paths cannot be submitted by renderer. Remote origins must not receive app capabilities.
10. Test Windows path edge cases (junctions, case, UNC/device/ADS, Unicode, long paths) and Linux symlink replacement races. Capability checks must not be advertised as an OS sandbox.
11. Check keyboard focus, modal trapping/return, screen reader announcements, zoom/text scaling, 900×640 and 1440×940. No control text clipping or inaccessible reader scroll region.
12. Build/install/run/uninstall NSIS on Windows, deb/AppImage on Linux; do not claim a format verified until installed/run. Do not delete user data during manual testing.
13. Capture real native screenshots for both languages/states, label platform and evidence. No keys, private paths, workspace contents or accounts in captures.

## Merge/release gate

- [ ] All above native acceptance items relevant to this slice verified.
- [ ] Resolved Cargo lockfile reviewed and locked-only CI enabled (bootstrap generation removed).
- [ ] CI runs actually observed; code review has no open blocker/high findings.
- [ ] Manual screen-reader/zoom and installer smoke checks recorded.
- [ ] User separately authorizes any commit/push/merge/release. No release workflow or tags created in this slice.

## Reference-shell UI checkpoint — revision 04

- [x] Empty initial timeline; no welcome content, fake history, tool output or diff.
- [x] Compact header/sidebar and bottom composer following the supplied reference.
- [x] Files initially collapsed; folder activation reveals existing real bridge consumer.
- [x] Draft typing/newlines and locale switch retain in-memory text; no send occurs.
- [x] Send/attachments/model/agent/terminal/settings disabled until implemented.
- [x] Localized agent-not-connected description; ID/EN browser axe checks pass.
- [x] Composer visible/in viewport at 900×640 and 1568×890; actual screenshots reviewed.
- [ ] Real provider-backed send/stream/stop and persisted chat sessions (later slices).
- [ ] Native desktop validation (unchanged gate).

## Backend B1 — partial stage 2–3 source checkpoint

- [x] Session/turn schema, query and migration source written; 18 direct SQL tests pass.
- [x] Session metadata/scoped history IPC and capability source registered (not native verified).
- [x] Provider contract, bounded text runner, safe state/event/control source written.
- [x] 18 Rust mock/repository tests written, isolated from production adapters.
- [ ] Run those Rust tests and compile native IPC. Source formatting is not compilation.
- [ ] Actual async worker/send/stop/event delivery and exclusive-owner restart recovery.
- [ ] Provider configuration and secure OS credential store (no plaintext fallback).
- [ ] Real OpenAI-compatible HTTP/SSE adapter against bounded local mock server.
- [ ] Real provider smoke with explicit user configuration; no secrets in chat/logs.
- [ ] Enable UI sending only after functional backend/integration gate, not for mock demos.

SQL checks use disposable SQLite data and shared `.sql` files. They do not run
rusqlite, Rust validation/mocks, Tauri or a live provider. No screenshot is needed
for this backend-only change; existing revision 04 UI is unchanged.

## Testing-plan correction after Raffia review

- [x] Inspect reference production-code injection + real-store/service testing;
      findings recorded in the existing backend document, not a new file.
- [x] Separate headless core tests from native desktop gates; do not require a GUI
      for provider mocks. A Rust toolchain/core build is still required.
- [ ] Extend existing Rust tests to reject overlapping requests without persisting
      the rejected input, prove other sessions progress, and prove stop-release before
      next turn with synchronization gates.
- [ ] Exercise the actual async send/stop service with an injected stream/event
      sink once that service exists (not a test-only alternative implementation).
- [ ] Run the Rust mock suite; do not count direct SQL or source inspection as its pass.

No tests were added or executed for this documentation-only review. Existing
schema/provider/IPC/platform/credential-store acceptance items remain open.

## Backend B2 — service lifecycle source checkpoint

- [x] Add start/ID-scoped stop/wait source to the existing production runner module.
- [x] Reuse the real runner/store; no duplicate backend or production mock.
- [x] Add eight channel-gated runtime tests to the existing Rust test file.
- [x] Add two production SQL tests to the existing Python suite; total20/20 passed.
- [ ] Compile/run all34 Rust tests, including new runtime/provider/thread cases.
- [ ] Verify real send/stop IPC, event serialization and bounded/nonblocking event sink.
- [ ] Complete exclusive-process restart ownership, spawn/panic/cleanup-failure tests
      and safe panic/diagnostic policy before live credentials/untrusted adapters.
- [ ] Implement secure provider config, OS store and actual bounded HTTP/SSE adapter.

The checkmarks above for source/test additions do not mean behavior was Rust-tested.
Stop only requests cooperative cancellation; a blocked provider remains reserved.
Native/UI send is still disabled. No new document/files or UI captures this slice.

## Backend B2.1 — cleanup fault source checkpoint

- [x] Add explicit normal-worker cleanup acknowledgment and stable safe failure code.
- [x] Preserve durable running guard on interruption failure; no blanket recovery.
- [x] Add five service tests to existing chat.rs (total31 written, NOT RUN).
- [x] Run SQL interruption-failure test with shared production query (total21 passed).
- [x] Rerun frontend13, lint/typecheck, format/diff checks; no UI changes.
- [ ] Compile/run Rust31; Cargo remains unavailable (explicit command exit127).
- [ ] Cover spawn/panic/abort/destructor failure and safe process-wide diagnostics.
- [ ] Verify accepted-worker cleanup error mapping with Rust fault tests actually run.

`backend_cleanup_failed` is an acknowledgment error, not a provider Turn state or
schema error category. A persisted running row may remain; do not enable unsafe
retry/global recovery or claim worker termination from wait timeout. Panic hook
privacy is unsolved. Frontend/browser results do not clear these backend gates.

## Backend B2.2 — buffered transport and PR split

- [x] Add fixed-capacity nonblocking buffered events using the production runtime.
- [x] Add3 real-runtime source tests to existing chat.rs, now34 written/unrun.
- [x] Separate Linux/Windows headless test+Clippy workflow from desktop setup.
- [x] Rerun SQL21 and format/diff checks; do not claim compiler or CI success.
- [ ] Execute Rust34+existing core tests and CI/platform gates, resolve/review lock.
- [ ] Finalize Backend1 merge readiness before treating it as completed.
- [ ] Backend2 provider/config/OS secrets/HTTP-SSE/send-stop-event IPC and recovery.

No actual PR exists for this branch at this checkpoint. Two PRs are a scope plan,
not two published PRs or permission to change this session's branch. Buffered
terminal events are best effort, acknowledgment/history authoritative; no UI send.

## Backend1 lock/reproducibility gate update

- [x] Real Cargo.lock from bootstrap48391760203,13/13 chunks and SHA-256 verified.
- [x] Structural review442 entries/checksums/sources/1335 edges; not full audit.
- [x] Remove generate-lockfile and temporary snapshot from final workflow.
- [x] Locked fetch/test/Clippy/deny/Tauri-Cargo build; pin cargo-deny0.22.3.
- [x] Post-job check for app lockfile mutation; retain7-day desktop audit bundles.
- [x] Read locked-only run48393055818: all5 passed at726503f; post-fix current HEAD still needs its own green run.
- [ ] Full audit BEFORE MERGE; manual native smoke and artifact/license review.

Ready for audit is not permission to merge, a smoke-tested installer or completed
live inference. Public repository artifact access applies; do not claim private
bundle storage. No backend2 provider/secrets/HTTP/SSE/IPC feature was activated.

## Floating workspace checkpoint — revision 05

- [x] Preserve TRULEK palette/top navigation and blank initial center.
- [x] Independent bottom-left/bottom-right toggles; panels start folded.
- [x] Paper-fold animation, reduced-motion alternative, hidden controls inert.
- [x] Panels consume space rather than cover composer; pointer/keyboard resizing.
- [x] Composer/context row follows available center; local draft survives toggles.
- [x] Project/file browsing retained; unavailable sessions/context tabs labelled honestly.
- [x] Escape/focus restoration, ID/EN Axe, compact-layout and resize browser regression.
- [x] Frontend build/lint/format, unit14/browser7, npm notices/audit checks passed.
- [ ] Installed desktop/manual screen-reader/zoom validation of new layout.
- [ ] Live provider send/stream/stop and session UI (not enabled by this redesign).

## Paper-crumple correction — revision 06

- [x] Crumple/squeeze with irregular silhouette, content distortion and crease shading instead of paper-hinge folding.
- [x] Remove header box/upper-right controls; main navigation belongs to the center canvas.
- [x] Move TRULEK wordmark/bird and language selection into the left sidebar.
- [x] Retain independent reserved-space panels, resize, focus/inert and reduced motion.
- [x] Record a looping GIF from the running UI (not an illustrative mockup).
- [x] Unit14/browser8, ID/EN Axe, rapid reversal and mid-animation regression pass.
- [ ] Native desktop/manual animation-performance and screen-reader checks remain outstanding.

## Panel overlap correction — revision 07

- [x] Reproduce sidebar-toggle overlap with context panel already open.
- [x] Confine animated paper to its reserved slot, leaving composer unobstructed.
- [x] Keep corner buttons clear of composer/footnote even with only one panel open.
- [x] Pixel regression through open/close frames at 900px and 1100px; fixed toggle geometry.
- [x] Preserve resizing/focus/inert/reduced motion; unit14/browser10 and build/lint pass.
- [x] Readable revision/view capture names; older Drive captures renamed without deletion.
- [ ] Native desktop/manual performance and live-provider integration checks remain outstanding.

## Smooth icon expansion — revision 08

- [x] Replace crumple with upward/inward expansion from each actual corner icon.
- [x] Matching 440ms ease-out layout/panel motion; reverse from current pose on repeated clicks.
- [x] Remove noise/displacement, crease layers, rotation/skew and crumple keyframes.
- [x] Keep composer unobstructed, buttons stable, resize/focus/inert/reduced motion intact.
- [x] Build/lint, unit14/browser11; anchor/reversal and 900/1100px pixel regressions pass.
- [x] Capture current UI GIF and screenshots with readable R08 names.
- [ ] Native desktop/manual performance and live-provider checks remain outstanding.

## Unified panel footer — revision 09

- [x] Align composer card and both panel bottoms; footnote outside the baseline.
- [x] Borderless icons visually integrated into open-panel footers below separators.
- [x] Hide both control labels if either panel is open; closed panel remains accessible.
- [x] Remove nested box styling from panel actions, project/file rows and search.
- [x] Retain outer panel borders, focus/resize, smooth reversal and no composer overlap.
- [x] Build/lint, unit14/browser13 pass; aligned/flush/unboxed states at 900/1568px verified.
- [ ] Native/manual desktop and live-provider verification remain outstanding.

## Floating Settings and supplied logo — revision 10

- [x] Remove the R09 footer and sidebar-bottom internal separator borders; keep outer frames.
- [x] Settings overlays chat without reserving layout space or discarding the draft.
- [x] Persist ID/EN before changing UI; safe errors remain visible inside the dialog.
- [x] Keyboard focus wrapping/inert background; Escape, close and outside-click dismissal restore focus.
- [x] Supplied bird geometry replaces hand-drawn sidebar/favicon/desktop icon artwork.
- [x] Build/lint, unit15/browser15 pass, including ID/EN Axe, 900/1568px and reduced motion.
- [ ] Confirm supplied artwork redistribution terms before release.
- [ ] Native installed-app/manual and live-provider verification remain outstanding.

## Sidebar bottom cleanup — revision 11

- [x] Remove the sidebar language picker and duplicate bottom folder action.
- [x] Borderless gear + Settings row at the bottom; no separator/nested box.
- [x] Keep language in the floating dialog, folder access elsewhere and center navigation.
- [x] Restore focus to either invoking Settings button without losing the draft.
- [x] Build/lint/format, unit15/browser17 pass; footer geometry checked at 900/1568px.
- [ ] Native/manual and live-provider release gates remain outstanding.

## Single Settings entry point — revision 12

- [x] Remove duplicate sidebar Settings; keep PENGATURAN in the top navigation.
- [x] Preserve collapse icon, unboxed footer, floating dialog, locale persistence and draft.
- [x] Build/lint/format, unit15/browser17; single-entry and footer checks at 900/1568px.
- [ ] Adapt the newly supplied full Settings layout in a future scope; not implemented here.
- [ ] Native/manual and live-provider release gates remain outstanding.

## Settings metadata and session UI — R13 large batch

- [x] Floating, searchable section navigation and scrollable General/Provider/Connection/About.
- [x] Native preset/model save, clear and status readback; ID validation and safe errors.
- [x] Unsaved edits survive section/close changes; discard restores the last read-back config.
- [x] Connection policy status is distinct from key-store/network readiness; no secret input.
- [x] Composer model shortcut opens Provider & Model; Send stays disabled.
- [x] Create read-only sessions; project/projectless scope, refresh and bounded pagination.
- [x] Read existing stored turn history as plain text; continuation ordinals and safe states/errors.
- [x] Reject stale scope/history responses; preserve the unsent draft; single-flight create.
- [x] Display caps: 250 sessions, 200 turns / 2 MiB history text.
- [x] Explicit development preview is memory-only; no generated replies or provider traffic.
- [x] Build/lint/format, unit28/browser23/SQL23 and runtime license inventory pass locally.
- [ ] Installed native metadata persistence/session roundtrip/manual IPC smoke remains required.
- [ ] Secure native credential entry and outstanding OS-store/transport activation gates.
- [ ] Live connection/model verification, message streaming and Stop UI are not implemented.
- [ ] Release compliance/artwork/manual-platform gates unchanged; no release authorized.

## Blank sessions / quieter copy — R14

- [x] New and existing zero-message sessions have a completely blank timeline after loading.
- [x] No empty-session history heading, icon, placeholder or explanatory note.
- [x] Real stored history, loading, safe errors and useful history controls remain.
- [x] Remove repeated scope/Settings/storage/draft prose; retain important safety disclosures.
- [x] Draft/disabled Send preserved; unit29/browser23/build/lint/format/SQL23/licenses pass locally.
- [ ] Previous R13 Linux headless CI has an unexpected busy failure (chat.rs:2088); unresolved, not a pass.
- [ ] Current-head CI and previously outstanding installed-native/live/release gates remain required.

## Ownership lease release — R15

- [x] Inspect R13 failure annotations; record R14 headless Linux/Windows pass without treating it as a fix.
- [x] Reproduce matching inherited-descriptor close-only BUSY mechanism on local Linux.
- [x] Implement last-Arc explicit unlock, including failed storage/recovery construction paths.
- [x] Add deterministic duplicate-descriptor/shared-exclusive and retained-Control regressions.
- [x] Keep acquisition fail-closed, stuck-worker retention and existing process tests unchanged.
- [x] Source a4460b2/CI48548984213: both headless Linux/Windows pass full Rust tests (including both new regressions), canonical fmt, strict Clippy and lockfile guards.
- [x] Same run: frontend and native Linux tests/credential lifecycle/Clippy/audit/deb+AppImage pass; native Windows tests/credential lifecycle/Clippy pass.
- [x] Source a4460b2/CI48548984213 ALL5 SUCCESS, including Windows pinned audit-tool build, dependency audit, NSIS packaging, artifacts and lock guards. Evidence is for that source, not a later docs-only run.
- [x] Local build/typecheck/lint/format, unit29/browser23/SQL23/diff pass; no local Cargo test pass claimed.
- [ ] Exact original CI interleaving unproven; installed-native/live credential/transport/release gates unchanged.

## Backend + frontend turn-control integration — R16

- [x] Typed native start/poll/Stop/ack bridge and renderer lifecycle UI.
- [x] Add bounded non-draining/non-secret pending-ticket discovery in coordinator/IPC/ACL + recovery consumer.
- [x] Explicit native-policy-revalidated Send; single renderer admission; preview/disabled production stay closed.
- [x] Input/output/event bounds, foreign/duplicate filtering, plain text and authoritative result reconciliation.
- [x] Stop retains ticket until completion; poll/ack retry never resends a prompt; uncertain start discovers tickets.
- [x] Recover pending tickets after renderer remount; do not claim durable tickets across backend restart.
- [x] Session isolation, newer draft preservation, stale Stop reply protection and global retry access.
- [x] Live completions survive older history replies; independent history cursor never skips unread pages.
- [x] Local build/typecheck/lint/format/diff, unit44/browser25/SQL23/licenses pass.
- [x] Source cec9702/CI48557221099 ALL5 SUCCESS: canonical Rust fmt/full tests/strict Clippy, frontend, native Linux/Windows credential lifecycle/audit/packaging/artifacts/lock guards. No local Cargo execution claimed.
- [ ] Real credential entry/transport activation/live send/installed-native IPC/manual smoke remain incomplete.
- [ ] Full coding tools/terminal and outstanding platform/security/compliance release gates remain incomplete.

## Windows credential management vertical slice — R17

- [x] Write/delete-only desktop store; all reads rejected; DisabledTransport unchanged.
- [x] Separate local-main-window capability/replace/delete IPC with fixed backend presets.
- [x] 1–2560 ASCII/no-whitespace bound, immediate zeroizing Rust-owned input, safe errors.
- [x] Coordinator revocation/uncertain-write policy reused; no secret DB/browser/env/file fallback.
- [x] UI masked input, capability revalidation, clear on submit/close/provider/section/error, explicit delete confirmation.
- [x] OS acknowledgment distinct from verified key/network; metadata/history unchanged; no auto-retry.
- [x] Linux/preview disabled explicitly; no Secret Service activation or secret readback.
- [x] Local build/typecheck/lint/format/diff, unit50/browser29/SQL23/licenses pass.
- [x] Feature source 354e22f / CI48560580922 ALL5 SUCCESS: canonical Rust fmt/tests/Clippy, isolated Windows management wrapper lifecycle, frontend and native Linux/Windows audit/packages/artifacts/lock guards. Later CSS/docs follow-up CI is separate.
- [ ] Framework/JS/native copies, JSON preallocation and synchronous OS-call latency are not certified solved.
- [ ] Linux DBus/prompt/read gates, Windows ACL, installed-native/manual/live/release checks remain required.

## R18 — pre-merge audit

- [x] Whole-PR code/config/CI/notices review; Windows write/delete-only and Linux/read/live gates preserved.
- [x] Invalid credential input can be discarded without IPC; regression added.
- [x] Remove HTTP fixture's connect-before-100ms assumption; synchronize real-request cancellation/revocation and cover pre-connect expiry; product deadlines unchanged.
- [x] Local unit51/browser29/SQL23, build/typecheck/lint/format/diff/licenses pass.
- [x] Three R18 screenshots uploaded to existing Drive trulek-ss; synthetic credential captures explicitly labelled (links in progress.md).
- [x] R18 final d57ca3c / CI48563412268 ALL5 SUCCESS; PR2 merged as 31e3f39 after audit. Failed e078479/CI48561837486 was not used as passing evidence.
- [ ] Installed-native/manual/live/security/compliance release checks remain deferred, not passed; no release/deploy approval.

## R19 — provider model catalog

- [x] User-facing API Key labels, Provider → Key → Fetch → Model flow in ID/EN.
- [x] Explicit fetch uses saved key and returns real provider IDs only; no fake production catalog/auto-request/retry.
- [x] Empty/error/loading states, sorted/deduplicated options, manual ID fallback and explicit config save.
- [x] Narrow fixed-preset native command/ACL/manifest; Windows catalog-only read separate from disabled inference.
- [x] Fixed HTTPS GET, no conversation, redirect/proxy/retry/decompression disabled; response/row/ID bounds and safe errors.
- [x] Fixed pool/one admission/deadline/epoch/shutdown/retained ownership; tests cover stalled native operation and cooperative cancellation.
- [x] Local unit57/browser29/SQL23/build/typecheck/lint/format/diff/licenses/npm audit pass; four labelled screenshots in Drive.
- [x] Feature source f0e6f98 / CI48572573097 ALL5 SUCCESS, including canonical fmt/tests/strict Clippy and Windows catalog-read lifecycle; final label/docs head must pass its own CI (PR3 evidence).
- [ ] Actual provider-key/catalog/installed-native manual validation remains unperformed (no real key/provider host access).
- [ ] Linux catalog/key management, live inference/tools/terminal and release security/manual/notices/compliance gates remain incomplete.
