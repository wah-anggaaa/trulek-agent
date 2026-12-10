# Implementation progress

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

Updated: 2026-12-09. Active branch: `arena/a5926a40-trulek-agent`.

**Current: BACKEND1 MERGED; BACKEND2 METADATA IN DRAFT PR2, HEADLESS VERIFIED.**
PR1 squash192ceb5 verified on main; exact final PR CI48401213491 all5PASS and main
pushCI48403561616 SUCCESS. Source audit fixed A1 SQLite NULL/CHECK via schema3 and
A2 README privacy/CI contradictions. User explicitly deferred still-unperformed
native/manual smoke to mandatory BEFORE RELEASE,not a pass;native distribution
notices/SBOM/compliance also pending. No release/deploy/live provider/send enabled.

Backend2 now adds bounded preset/model metadata and atomic/revalidated persistence
in existing provider.rs/repository.rs,plus5 Rust tests in existing chat.rs (42total).
Fresh CI48469939056 at f8f73bb headless Windows+Linux both SUCCESS (42chat,
canonical fmt,strict Clippy,lock guard);frontend SUCCESS including SQL23/unit13/
browser5/full gates. Native jobs at this checkpoint still running;latest PR2
checks authoritative. Local Cargo remains absent(exit127),but new Rust now really
compiled/ran in CI. No OS credential store/HTTP-SSE/send-stop IPC yet.
[PR2](https://github.com/wah-anggaaa/trulek-agent/pull/2) OPEN DRAFT,7changed existing
files. Feature321adca + ancestry-only main syncf8f73bb verified no content changes;
main ancestor of feature after sync. No new branch/force-push/PR2 merge/release.
Details/limits/next slice in existing backend.md. Backend2 is NOT complete.

Everything in the original status/checkpoint log below is historical, superseded
by this current summary and subsequent audit evidence. Preserve the chronology,
but do not use initial 'Cargo unavailable/no CI' statements as current CI status.

## Historical initial status

| Work                                                                | Status                            | Evidence / remaining work                                                                         |
| ------------------------------------------------------------------- | --------------------------------- | ------------------------------------------------------------------------------------------------- |
| Initial repository/Drive inspection and plan                        | DONE                              | Originally README-only, clean tracked diff; all four Drive reference files read                   |
| Tauri/Rust/React/Vite foundation source                             | IMPLEMENTED, NOT VERIFIED NATIVE  | Narrow IPC and main-window capabilities; native build pending                                     |
| Workspace/reader UI, Indonesian + English                           | DONE (frontend checkpoint only)   | Unit and synthetic-browser tests; real UI screenshots                                             |
| Native picker, directory capabilities and bounded text reader       | NOT FINISHED                      | Code and tests written; Rust unavailable                                                          |
| SQLite migration, recent projects and locale persistence            | NOT FINISHED                      | Code/reopen tests written, not executed; no migration run against user data                       |
| Read-only frontend/error/cancel behavior                            | DONE (bridge-consumer tests only) | Does not certify native I/O                                                                       |
| Frontend dependency inventory and runtime/font notices              | DONE for current npm lock         | 274 package metadata entries, actual runtime license texts, OFL fonts bundled locally             |
| Native dependency lock/notices/audit                                | NOT FINISHED                      | Cargo resolution unavailable; no invented lockfile or SBOM                                        |
| Windows/Linux CI configuration                                      | WRITTEN, NOT EXECUTED             | Least-privilege read token, no release workflow; lockfile bootstrap must be reviewed before merge |
| Windows/Linux compile/install/native smoke                          | BLOCKED / NOT FINISHED            | No local Rust/Cargo/WebKitGTK build prerequisites or Windows runner                               |
| Native screenshots                                                  | NOT FINISHED                      | Browser evidence is clearly labelled, not a native substitute                                     |
| Provider/session/agent/shell/MCP/Skills/DSH/browser/backup/OpenCode | NOT STARTED                       | Later milestones; not scaffolded with fake controls                                               |
| Release/signing/ACP                                                 | NOT STARTED                       | No tag, release, upload, cloud deployment, or updater                                             |

## Actual checks

- `npm ci`: passed from the committed-format npm lockfile (lockfile is working-tree content, not committed yet).
- `npm run format:check`, `npm run lint`, `npm run typecheck`: passed at frontend checkpoint; rerun after every final documentation/test edit.
- `npm run test -- --run`: 11 frontend/contract tests in final suite (see tool output for final execution). The first test-first run failed because App/localization modules did not exist; later a duplicate-label test selector was fixed without excluding tests.
- `npm run licenses`: passed; 274 npm package metadata entries. This is not full legal/security certification or native dependency review.
- `npm audit --audit-level=high`: passed, zero vulnerabilities reported by npm at time of check.
- `npm run build`: passed; checked production JS does not contain the synthetic fixture dataset. This is a **frontend build**, not Tauri/native build.
- `LD_LIBRARY_PATH="$PWD/.cache/chromium-libs/lib" CHROMIUM_EXECUTABLE_PATH=/tmp/chromium EVIDENCE_DIR=artifacts/screenshots npm run test:e2e`: four synthetic-browser tests passed, including axe A/AA scans of empty/reader in both locales, keyboard dialog/cancel and no non-local runtime requests.
- The first browser run was blocked by missing `libnspr4.so`. Test-only Chromium and its bundled supporting libraries were installed/extracted under ignored `.cache` and `/tmp`; then all browser tests ran. None is bundled with TRULEK or added as a product dependency.
- `npm run tauri -- info`: confirms missing Rust/Cargo/rustup and reports unavailable Linux desktop prerequisites.
- `cargo test --manifest-path src-tauri/Cargo.toml --no-default-features`: attempted; failed before execution, `cargo: command not found`. No Rust tests ran.
- Rust sources were formatted using test-only `@scalar/rust-fmt@0.5.0` (WASM rustfmt, ignored local tooling). This is **not** a `cargo fmt` pass; canonical cargo fmt and Clippy are pending.
- Native builds, cargo-deny, installer smoke and GitHub Actions: NOT RUN.

## Screenshot evidence

Six actual browser-rendered screenshots, revision 02, generated by Playwright with synthetic data only:

- `2026-12-09_tahap-01_workspace_web-preview_id_empty_rev-02.png`
- `2026-12-09_tahap-01_workspace_web-preview_en_empty_rev-02.png`
- `2026-12-09_tahap-01_workspace_web-preview_id_reader_rev-02.png`
- `2026-12-09_tahap-01_workspace_web-preview_en_reader_rev-02.png`
- `2026-12-09_tahap-01_workspace_web-preview_id_error_rev-02.png`
- `2026-12-09_tahap-01_workspace_web-preview_id_collapsed_rev-02.png`

Standard viewport: 1440×940; collapsed navigation: 1000×760. The visible banner identifies web preview and in-memory fixtures. Native captures remain pending. Screenshot/trace artifacts and downloaded references are excluded from Git and the build. Upload records are in the Drive index; no product telemetry or automated Drive upload feature is introduced.

[Drive plans](https://drive.google.com/drive/folders/127Ym6BMxopxs5oQpOKRpnfH3S-IHwd-T) · [Drive screenshots](https://drive.google.com/drive/folders/1rGdvYgwyphAIVY54AepKiLfgJD4ufBaR)

## Review pass and outstanding gates

Manual source review covered newly added source/config/tests/CI, existing README changes, excluded artifacts, text rendering, no raw native errors, explicit preview boundary, local fonts, IPC command names/capabilities, directory handles, SQLite migration/queries, and CI permissions. This is a second source review pass, **not** a completed independent native/security audit.

- **Blocker, open:** Rust/native compile/tests, lockfile resolution, transitive native licenses and Windows/Linux runtime/installer verification are unexecuted. Do not merge or claim stage 1 finished.
- **High, gate open:** Windows junction/UNC/device path behavior and symlink race protections need real native tests; code inspection is insufficient security evidence.
- **Medium, addressed in source, pending native proof:** replace path-prefix-only access with directory capabilities; block symlinks/reparse points and Windows ambiguous/device paths; recheck regular-file metadata after open; Unix nonblocking opens; cap bytes/entries; serialize state; prevent overlapping picker dialogs.
- **Medium, addressed in source, pending native proof:** database init failures leave the UI able to display a localized storage error instead of resetting data; future schemas fail closed. Fixing storage requires app restart; there is no destructive recovery button.
- **Low, fixed:** duplicate accessible open-folder labels in tests; increased tiny metadata sizes after reviewing revision 01 screenshots; retained revision 01 locally, revision 02 is selected checkpoint evidence.
- **Remaining manual UX:** screen-reader testing, text scaling/zoom, minimum native window, and native modal parenting/focus must be tested on Windows/Linux. Automated axe checks do not replace them.

## Next action

Finish stage 1 validation on a runner with the official pinned Rust and Linux/Windows prerequisites. Resolve/review Cargo.lock, run native tests/format/Clippy/license gates, build and smoke real desktop/installer, capture native screenshots and update Drive statuses. Only then mark the overall slice DONE. Do not silently skip this gate and begin provider/agent milestones.

## UI revision 03 — empty initial center (2026-12-09)

DONE for the requested frontend change: removed the entire central welcome/intro,
large title, illustration, feature columns, action button and milestone card.
The initial `.main-scroll` now contains no children. No replacement chatbox,
onboarding or placeholder was added. Existing toolbar, preview safety notice,
error reporting and footer remain outside this blank content area. Folder access
is retained on the sidebar plus button; keyboard focus returns there on sample
dialog cancel. Opening a project still enables the existing reader.

Removed unused welcome-specific CSS/icons. Updated regression tests to use the
sidebar folder action and assert the center is empty. Verification: lint,
typecheck, production frontend build, **12/12 unit/contract tests** and **4/4
browser tests** passed, including ID/EN axe checks. New actual browser captures
are named `*_rev-03.png`; older evidence is retained. The ID/EN empty-state
captures are the evidence for this change. Native validation remains pending;
this change does not mark stage 1 or chat functionality complete.

## UI revision 04 — reference-aligned shell (2026-12-09)

**DONE for frontend layout; chat/agent functionality NOT DONE.** The user asked
to follow the supplied reference first. Reopened the original
`desktop-code-run.png` and UI direction before implementing. Replaced tall branding
and workspace-onboarding styling with a 52px header, compact top navigation,
232px project sidebar, empty central timeline and a bottom-anchored amber-border
composer. Removed the sidebar marketing block. Files starts collapsed and opens
after workspace activation; folder/read/filter/locale/error behavior remains.

The draft is editable local React state only and not persisted or submitted.
Enter inserts a newline. Send, attachments, model/agent selectors, Terminal and
Settings are visibly disabled; localized agent-not-connected status is adjacent
to send and programmatically describes the textarea. No fake conversation,
sessions, working state, diff, token usage or backend/model identity is invented.
Reference branding/text/assets are not shipped. The explicit web-preview notice
is retained, so this is not a claim of pixel-identical or native reproduction.

Updated: `src/App.tsx`, `src/styles.css`, locale dictionaries, unit/E2E tests,
README, ADR, acceptance checklist and this progress log. No Rust/backend changes.

Final checks: format, lint, typecheck and frontend build **passed**;
**13/13 unit/contract tests** and **5/5 browser tests passed**. Browser coverage
includes initial empty timeline, draft/newline behavior, locale switch preserving
draft, disabled send and terminal, Files initially collapsed, keyboard folder
cancel/focus, workspace browsing, binary errors, ID/EN axe scans, no external
runtime requests, and composer bounds at 900×640. Visual review of actual
1568×890 (reference-size) and 900×640 captures passed. Native checks remain pending.
During adaptation, a test still used the removed reader-only folder button and
TypeScript rejected a Playwright-only `exact` option in Testing Library; both
were corrected to use the real sidebar action before the final passing runs.

Actual revision 04 captures were generated for both languages, reader/error,
collapsed navigation, the reference-size initial state and a compact draft.
Selected checkpoint captures are uploaded to `trulek-ss`; older evidence is kept.
The reference is only the visual direction; it does not justify claiming agent,
provider, shell or native functionality has been completed. No commit/push/release.

## Obsolete screenshot cleanup and backend clarification (2026-12-09)

At the user's explicit request, removed 18 generated local captures from revisions
01–03. Trashed (recoverably) all eight revision 02/03 PNGs previously uploaded to
`trulek-ss`; retained its four current revision 04 PNGs and index document.
The original supplied reference and all planning documents are untouched. This
request supersedes the older retain-all-revisions statements in the historical
entries above. Those old screenshot links are no longer active design evidence.
The live Drive screenshot index was replaced with the four current links and
cleanup/status information; no UI changes or new captures were needed.

Clarification: workspace backend source already exists, but native compilation
and test execution have not happened. `cargo` and `rustc` are still absent from
PATH at this checkpoint. The provider/chat/agent backend has not been implemented.
Missing native prerequisites block verification, not source development; they
should not be presented as a reason that backend code cannot be written/reviewed.
Prioritize backend completion/validation over further unsolicited visual changes;
keep implemented, tested, and unverified statuses separate. No new test pass,
native run, commit, push, merge or release is claimed in this cleanup-only turn.

## Backend-first checkpoint B1 (2026-12-09)

User authorized backend work first, including mock-based development. This
supersedes the earlier strict sequencing statement preventing any stage 2–3 work
before native stage 1 validation; it does NOT mark that native gate complete.

**Implemented in Rust source, NOT yet compiled/tested natively:** session creation,
scoped/paged lists and turn history; schema v2 transactional migration; preserving
session project identity when trimming recents; provider/stream/control contract;
bounded text runner with persistence-before-events, safe failures, cooperative
cancel/deadline, partial response and context isolation. Three session-only IPC
commands and a local main-window ACL were added. No provider send/stop IPC or UI
changes. Default provider fails closed; no production mock/canned responses.

**Actually passed:** 18 direct SQLite tests using the production migration/query
SQL, plus the existing 13 frontend/contract tests; lint and typecheck. SQL tests
are not Rust execution. Additional final gate results are recorded in tool output.
**Written, unexecuted:** 18 Rust mock/provider/repository tests. The explicit Cargo
attempt failed before execution (`cargo: command not found`). Rust sources were
WASM-formatted, not cargo-fmt certified. No new runtime dependencies or fabricated
Cargo.lock; Python is test-only. Native CI was updated to run SQL tests too, not run
remotely. No commit/push/merge/release.

Read [backend.md](backend.md) for exact scope, contract, byte/page bounds, what
mocks cover and what cannot be claimed. Open gates include native compilation,
secure credential store/provider config, actual HTTP/SSE adapter with local mock
server, asynchronous send/stop supervisor, exclusive-owner crash recovery, and UI
wiring. Existing stage 1 Windows/Linux/security/license gates remain pending.

Source review corrected three important boundaries: completed context is loaded
after claiming the unique active turn; project metadata referenced by sessions is
not deleted by recent trimming; orphan recovery is explicit rather than run on
every DB connection (which would cancel another live worker). SQL tests exercise
migration rollback, future-schema refusal, byte limits, isolation, terminal-state
guards and session-project retention. These do not replace native security review.

No UI change, so no new screenshot/upload. Four current revision-04 Drive captures
and eight local revision-04 scenario captures remain relevant; removed older
screenshots were not regenerated. Documentation and the Drive backend addendum
record implemented/tested/unverified separately. Overall backend and product:
**NOT FINISHED**.

B1 final verification: format/lint/typecheck/build frontend passed; direct SQL
**18/18**, frontend/contract **13/13**, and browser regression **5/5** passed.
License metadata/runtime-text gate passed (274 packages); npm audit reported zero
vulnerabilities. Rust mock suite remains **18 written / 0 executed**, not green.
Drive master body updated to version 3 and backend B1 addendum uploaded:
https://docs.google.com/document/d/1usy8IEgbpc6A4u1z8Ne_75WAMVyMUvi7aSCe19cd8AQ/edit
No screenshot capture was requested from the regression run; UI is unchanged.

## Existing-document correction and Raffia test review (2026-12-09)

User requested updates in existing documents only, with no new files. No new
source/test/document files were created in this step, and no existing documents
were deleted or re-uploaded as new Drive items. No UI changes/screenshots.

Read Raffia's production test injection pattern at pinned commit
`9308fecd79e843e28b2a6bbe1107defdf914e4b5`: real `runAgent` + injected async
`streamFn`; real isolated SQLite; real ephemeral-port HTTP/SSE integration with
mock inference; provider fakeFetch/routing tests; selected concurrency/stop/
steering lifecycle tests. Detailed findings and pinned source links were added
in place to [backend.md](backend.md). Reading source is not running that suite.

Corrected testing plan: run the production Rust core and repository with injected
provider and event sink, then the real send/stop service once implemented. Add
missing concurrency/no-extra-message/stop-release cases to the existing Rust test
file, not a duplicate backend. Backend mocks can be headless: `--no-default-features`
does not require desktop GUI libraries, but still needs Rust/core dependencies.
The actual blocker here is the absent Rust toolchain, not an inherent need to
launch Tauri for mocks. Native IPC/platform tests remain separate.

This turn is research/documentation only. Previous checkpoint results remain
18 direct SQL tests passed, 18 Rust tests written/unexecuted, 13 frontend tests and
5 browser tests previously passed. No new backend implementation or pass claimed.
No commit/push/merge/release. Future progress updates must edit existing local and
Drive documents in place unless the user explicitly requests another document.

## Backend B2 — headless worker lifecycle source (2026-12-09)

Continued backend using the reviewed Raffia pattern. Existing files only:
`chat/runner.rs` (shared preparation + real headless ChatRuntime),
`chat/repository.rs` (targeted ID-scoped interruption), `tests/chat.rs` (eight
service-level channel-gated tests), `test_chat_sql.py` (two actual multi-connection/
cleanup SQL tests), README and existing backend/progress/acceptance documents.
No new files/documents, migrations, runtime dependencies, IPC grants or UI changes.

Source implements start/ID-scoped stop/wait acknowledgment, up to four active
provider turns per runtime, conflict rejection before appending input, separate
worker SQLite connections, cooperative cancellation without premature release,
stale-ticket protection, resource cleanup before terminal notification, and
best-effort targeted interruption on worker errors. The core runner is reused.
No new mock is registered in production; no HTTP server or fake successful reply.

**Actually passed now:** direct SQL20/20, frontend/contract13/13, browser5/5,
lint/typecheck/frontend build. **Rust26 tests written, NOT executed/compiled**;
WASM syntax-formatting is not canonical cargo fmt or Rust type checking. Missing
Rust toolchain remains the headless gate; desktop GUI is not required for mocks.

Read backend.md B2 section for exact lifecycle/cleanup guarantees and limits.
Native send/stop/event IPC, secure provider config/OS secrets, actual HTTP/SSE,
exclusive-owner crash recovery, panic/diagnostic policy and Windows/Linux tests
remain open. A non-cooperating provider or blocking event sink cannot be killed by
this service; stop/wait timeout is not a false completion. No more screenshots
were generated; four Drive revision04 captures stay current. Existing Drive
backend document updated in place, no uploads/new documents. No commit/push/merge.

## Backend B2.1 — explicit cleanup acknowledgment (2026-12-09)

User requested continued backend work and a report after every work slice.
Existing runner now surfaces accepted-worker cleanup failure as the safe code
`backend_cleanup_failed`, attempts memory release even if DB interruption fails,
and leaves the durable running guard intact. Normal terminal paths avoid an
unnecessary second DB open. Drop remains an idempotent best-effort unwind
fallback, not panic containment. No global panic hook is installed; privacy and
concurrent-hook ownership remain real gates, not implicitly solved.

Five more real-runtime Rust tests written in existing chat.rs: partial provider
failure categories/next turn, provider-open failure, runtime-drop cancellation,
DB cleanup fault injection/durable retry block, and provider-drop/persist-before-
terminal observation. Current **Rust31 written, all uncompiled/unrun**. Explicit
headless Cargo command retried, exit127 `cargo: command not found`.

Added one direct production SQL fault test to the existing Python file; **21/21
actually passed**. Frontend13/13, lint, typecheck, format and diff checks passed.
No browser/build/license/audit rerun; their prior results are historical. SQL is
not a Rust runtime test. No new files/docs/dependencies/migrations/IPC/UI changes,
screenshots, commit/push/merge/deploy. Drive00/01/02 updated in place, same IDs.
Backend still not done: Rust execution first, spawn/panic/diagnostic policy,
exclusive process recovery, bounded native event transport, provider config/
HTTP/SSE/OS secrets and platform tests before UI send. Detailed contract/limits
are in backend.md B2.1; no live provider has been enabled.

## Backend B2.2 — bounded event receiver and CI split (2026-12-09)

User asked to finish backend with up to two PRs if large. Proposed boundary:
Backend1 current session/repository/runner/lifecycle/buffered transport and actual
headless verification; Backend2 live provider/config/OS secrets/HTTP-SSE/native
send-stop/events/restart integration. Existing frontend work stays; no branch
switch/new PR/commit/push. `gh pr view` reports no PR for this branch currently.

Existing runner gains start_buffered: a64-entry try_send channel, no external sink
callback on worker, ID-scoped cancellation on overflow/disconnect. Events can be
lost including terminal; the handle result/history is authoritative. Disconnect
is noticed at next emission, not during stuck I/O. Original callback API remains
trusted-only. Three deterministic tests appended to existing chat.rs, total34
written/uncompiled/unrun; fixed unnecessary mutable reader in a previous test.
Existing CI has independent Windows/Linux no-default-feature backend-headless jobs,
separate from desktop prerequisites; workflow source only, not executed on GitHub.

Actually rerun: SQL21/21, format/diff checks. Other earlier passes not rerun here.
Toolchain still absent; official Rust release metadata has no GitHub binary assets.
No new files/documents/dependencies/migrations/IPC/UI/screenshot, no git publication.
Do not accumulate claims of Rust success; next blocking step is compiler/CI with
reviewed lock and core/platform gates. See backend.md B2.2 for PR acceptance and
remaining security/ownership/panic limitations. Report after this slice as requested.

## Backend1 draft PR and actual CI (2026-12-09)

After explicit continuation of commit/push/draft request, published PR1, kept draft,
no merge. Commits3ad4b96 initial,29e737b/6d8b315/ed1e6a7 bounded diagnostics,
dc6c2e8 dependency+Windows test fix. First run Linux headless passed but Windows
33/34 failed at five-second wait during64 durable delta writes; separate SQLite
advisory found by cargo-deny. Diagnostic annotations were necessary because
redirected Actions log/artifact downloads are blocked by outbound host limits.

Fixed only overflow-test time budget (90second provider/120second wait, same exact
queue saturation/cancel assertions). Updated rusqlite=0.43.0 and rfd=0.18.0 based
on advisory/upstream releases/MSRV review; no advisory ignores or skipped tests.
Run48388527843 at dc6c2e8 passes both headless platforms/core tests/chat34/cargo
fmt/Clippy, both native tests/Clippy/dependency audit steps and frontend pipeline.
Linux deb/AppImage and Windows NSIS bundling passed; installer smoke not run.
Local Cargo still absent; this is GitHub execution, not a new local compiler.

Cargo.lock exists as CI artifacts, not yet reviewed/committed. Download attempt
failed at storage redirect; do not invent lockfile or call bootstrap CI reproducible.
Need real lock artifact retrieval/review/check-in and locked-only workflow, then
rerun, plus audit before merge/manual native gates. Backend1 remains unfinished.
No UI change, no new screenshots/docs. Existing docs updated with current evidence;
old no-commit/unrun statements in historical log remain checkpoint history.

## Backend1 lock bootstrap resolved; locked-only verification (2026-12-09)

Retrieved actual Cargo output from bootstrap run48391760203 via GitHub annotations
without extending CI permissions.13/13 compressed snapshot chunks,raw SHA-256
4d783660b926f1a81a10dff897bea7c64a76711e7c40910ce21d3438fcc39779 matched.
Reviewed442 entries/all registry checksums/crates.io-only sources/1335 resolvable
edges/direct manifest versions. Not a full source/legal/security audit. Added the
required112581-byte Cargo.lock in commitbc2be31; no new report/docs/module/UI files.

Removed temporary snapshot and generate-lockfile steps. CI fetch/test/Clippy/deny/
Tauri cargo packaging now use --locked; pinned cargo-deny0.22.3; reject app lock
changes with git diff. Seven-day desktop bundle audit artifacts added; public repo
visibility applies, not private storage. No releases or installers executed.

Current evidence source is locked-only run48392729404 and following PR1 checks.
Prior implementation run48388527843 all5 jobs passed; not a substitute for current
locked checks. Local Cargo absent; SQL21/format/diff rerun passed. Backend1 code+
automated scope becomes ready for audit only once locked checks pass. Separate
full audit/manual native smoke/license-notice distribution gates still open;
keep PR draft and DO NOT MERGE. Report actual final run result to user.

## Pre-merge audit slice

User requested audit, then merge only when completed. Reviewed production core,
SQL/migrations/commands/ACL/CSP/workspace/IPC/frontend/CI/dependency policy. Found
and reproduced state-code CHECK NULL acceptance; fixed with schema3 migration in
f069fbc (not merely changing an unapplied version2 definition). Data/guards/indexes
preserved on valid upgrade; invalid old rows fail closed with complete rollback.
37 Rust chat tests now written; local shared SQL23 pass. Local frontend13,
lint/typecheck/build/licenses/npm audit pass; no native manual results fabricated.
README privacy/CI/lock contradictions corrected. Post-fix CI48396803670 and final
PR checks must pass. Full native artifact notice review remains a distribution gate;
manual native acceptance is still a pre-merge gap. No merge while those are open.

## Explicit native-smoke gate decision

After source fixes and exact-head run48397203925 all5 success, user selected
“Merge fondasi; smoke wajib sebelum rilis” in the clarification UI. Permission is
to defer that manual gate to release and merge the bounded audited foundation
once final checks pass, NOT to mark tests executed. Installer/native launch/picker/
restart/accessibility and distribution notices remain unchecked. Earlier requests
for audit-first and no release still apply; audit code complete after A1/A2 fixes,
manual release verification outstanding. PR1 is authoritative for merge status.

## Backend2 local configuration slice

Five production Rust tests added (42chat total),currently UNRUN because local Cargo
absent. Added fixed HTTPS presets OpenAI/DeepSeek and conservative128byte model
validation;private fields/no Deserialize bypass,Debug redacted. Existing SQLite
preferences stores only preset/model in one transaction;one-statement getter
revalidates/never mixes snapshots,scoped clear preserves chat/locale. Injected
second-write rollback and fail-closed adapter tests written. No credentials,
network,IPC,UI/dependency/lock/schema/doc files added. Existing SQL23/frontend13,
lint/typecheck/format/diff pass;literal production config-SQL smoke passes,not a
Rust pass. Await permission for commit/push/draftPR2 and main-into-current-branch
sync so fresh CI can execute the new Rust code without duplicating Backend1 diff.

### Backend2 publication authorization received

User selected “Ya,buka draft PR#2”:commit/push and local main sync on the same
branch approved to obtain actual Rust CI. No PR2 merge/release or force-push.
This checkpoint precedes publication/check results; live draft PR checks are
current evidence,not the earlier Backend1 run.

### Backend2 actual headless verification

User-approved publication completed:321adca feature,f8f73bb ancestry sync,PR2 open
draft with7file Backend2-only diff. Run48469939056 new-source headless Windows/Linux
both PASS (42chat/fmt/strict Clippy/lock guard) and frontend PASS(SQL23/unit13/browser5).
This supersedes unrun/unpublished source checkpoints above. Native/final docs HEAD
results follow live PR2 checks;Backend2 still incomplete,not authorized for merge.

### Windows native tool-install failure

1727de1/run48470452459 headless Windows/Linux and frontend PASS;Windows native
tests/Clippy PASS,but cargo-deny installation exit1 before app audit/packaging.
Only exit annotation available,root cause not yet known. Do not call all5 green.
6a0dda8 adds bounded25line escaped diagnostics to the existing pinned/locked tool
install,no bypass/retry/version change/continue-on-error. PR2 now8existing-file
delta (workflow added),not7. Await diagnostic/latest checks;no PR2 merge/release.

## Local toolchain setup check after user correction

Cargo belongs at development setup,not the final stage. Actual installation
preflight now performed:Rust/Cargo/rustup absent;C/C++/make present;no apt candidates
in local metadata or cached Debian archives. Official static.rust-lang.org pinned
manifest and sh.rustup.rs both failed curl35 SSL_ERROR_SYSCALL. Official GitHub
Rust1.100.1 release has no binary assets. Therefore local installation is BLOCKED,
NOT completed;no installer executed,TLS bypass,unverified mirror,pin/dependency/
lock/system-package change. Need official download access or verified official
Linux x86_64 toolchain archives,then run local --locked core tests/fmt/Clippy.
Details in backend.md. Existing Backend2 CI48471493248 at108c1cb ALL5PASS remains
remote evidence,not a local pass;PR2 draft unchanged. Setup note saved locally,
not committed/pushed just to trigger another native rebuild.

## Option1 — CI-first and cache validation

User selected CI-first continuation. Publish earlier official-host setup blocker
notes with current cache work,not as a claimed local install. Existing workflow
adds pinned official cache6.1.0 restore/save,OS/image/compiler/lock/lane isolation,
bounded registry/target directories and exact-version isolated cargo-deny binary
cache. No credentials/config/advisory/user-data/final-bundle cache,no broader
permissions. All five jobs/tests/fmt/Clippy/locked audit/package/lock guards remain;
only pinned tool compilation can be skipped on exact cache hit after which its
version and actual audit still run. Build cache save only on success.

Local YAML/Bash/static gate preservation and synthetic tool-version/failure-exit
tests PASS,format/diff PASS;no local Rust pass. Next observe cold run then same
commit successful warm rerun/cache notices and timings;no unmeasured speed claim.
PR2 remains draft,Backend2 incomplete. Next functional work is OS secret store,
origin binding/no plaintext fallback,then HTTP-SSE/recovery/native event wiring.

### Option1 cache verification result

Commit3e99c1c,Actions48475073112 attempts1 and2 both ALL5 SUCCESS. Confirmed
same-commit warm exact build hits Linux headless plus Linux/Windows native;
both native cargo-deny0.22.3 binary caches exact-hit,version checks and actual
locked audits successful,packages rebuilt/uploaded. Native elapsed cold→warm:
Linux9m17→3m45,Windows9m20→4m15. One observed pair,not guaranteed future speed.
Windows headless missed under a different runner/compiler fingerprint and
passed normal build/tests(2m05→2m19);cause within fingerprint not proven because
job-log blob egress fails. No cache-scope weakening to manufacture a hit.
Linux headless52→35s;frontend53→64s. Cache tradeoffs/size documented in backend.md.
All mandatory gates remain. Local Cargo absent;Backend2 still incomplete;
PR2 draft/no merge/release/manual smoke claim. Docs follow-up does not modify
the workflow/application inputs tested at3e99c1c;latest-head CI tracked on PR2.

## Backend2 — credential boundary continuation

Implemented trusted injected CredentialStore/Vault,redacted non-Clone/non-Serde
Secret and origin-bound immutable config/secret lease,with separate fixed
OpenAI/DeepSeek account identities. No raw OS errors,no plaintext fallback,no
startup/native-store/HTTP adapter registration.18 new Rust tests in chat.rs
(60total) plus4 compile-fail doctests cover bounded/header-safe input,redaction,
rotation/delete failures,missing vs locked/denied/corrupt,uncached reads,strict
origin mismatch and config-edit/SQLite-no-secret integration.

Local SQL23/frontend13/lint/typecheck/format/diff PASS;WASM source formatting only.
Real Rust60+4doctests/fmt/strict Clippy/locked audit/native packages need actual CI
on this change. Dependency/lock/schema/IPC/UI/workflow unchanged. Existing latest
baseline a4f6d64/run48477022128 ALL5 SUCCESS predates these new source changes.

Still NOT done:actual Windows/Linux OS stores/native smoke,secret zeroization and
native-buffer hygiene,HTTP-SSE/mockHTTP+deadline/cancel,active-lease revocation,
exclusive-owner recovery and native send/stop/events. An immutable lease is a
snapshot,NOT deletion-triggered cancellation. Backend2 stays incomplete;PR2 draft,
no merge/release/provider activation. No model/key secrets used in testing.

### Credential-boundary CI result

Source d5d0936/run48479753028 ALL5 SUCCESS,verified by API and watcher exit0.
60chat Rust tests plus4 compile-fail doctests run in real headless/native CI
Windows+Linux;canonical fmt/strict Clippy/locked audit and native bundles/artifact/
lock guards all pass. Frontend SQL23/unit13/browser5 and existing checks pass.
Native Linux4m03,Windows4m54. Local Cargo remains absent,no local Rust-pass claim.
Boundary slice complete for stated scope,NOT OS credential implementation or
Backend2 completion. Existing app remains unavailable/send disabled;no secret
store is registered,zeroization/native stores/HTTP/lifecycle still open. PR2
OPEN DRAFT,no merge/release. Existing documents updated,no new report file.

## Backend2 larger batch — native credentials + bounded HTTP/SSE (CI pending)

Implementation in progress:explicit Windows Credential Manager and Linux Secret
Service DH-encrypted-session adapters (no startup/IPC registration);owned Secret
buffers now use pinned zeroize;reqwest async transport behind existing synchronous
Provider/TextStream with deadline/cancel polling,no proxy/redirect/automatic retry,
fixed preset HTTPS destinations,bounded SSE/text/context and real loopback tests.
Adds explicit ephemeral native credential roundtrip CI and Linux locked/missing-bus
tests. No live credentials/external inference calls or UI activation.

Local Cargo remains absent. Read-only temporary CI resolver generated a candidate
in RUNNER_TEMP,without altering checkout or locked required gates. Candidate
annotations initially hit GitHub10-notices/step and4096-character/message limits;
reporting corrected,then gzip/base64 reconstruction checked against job SHA256.
Resolver at92b1dc0/run48482238472 generated lock
5d9e77af4d1e48c339e8927447d5685e21bdfe87b9292cfeab0b53c4abdb1ba0:
442→515packages,no removals/all prior checksums unchanged;new TLS/crypto/DBus
features account for added graph. Earlier resolver-stage required jobs FAIL
--locked intentionally while manifest/lock differed,NOT source/test success.
Temporary resolver removed after obtaining candidate;normal locked gates remain.
Actual new-source Cargo/fmt/Clippy/audit/package/native-store results PENDING CI.

Linux library decodes DBus payload before app4096-byte check;strict preallocation
bound remains a gate. Zeroize protects owned buffers,NOT all upstream HTTP/DBus/
OS copies. Config leases still snapshots;no global revocation/exclusive-owner
recovery/native send-stop-events integration yet. Batch not Backend2 completion;
PR2 remains draft,no merge/release/deploy. Existing manual native smoke and native
artifact notice/SBOM/compliance gates remain before release.

### Larger-batch source CI verified

Source d94c514/run48485497781 ALL5 SUCCESS,API verified+watcher0. Windows actual
Credential Manager save/read/rotate/delete test PASS;Linux isolated DH Secret
Service roundtrip and locked-store tests PASS,missing-bus child PASS.18new HTTP/
zeroize unit tests plus60chat/4doctests,canonical fmt,strict Clippy,locked audit,
frontend SQL23/unit13/browser5 and native deb/AppImage/NSIS/artifact/lock guards PASS.
Local Cargo remains absent;these are real REMOTE tests,not local compilation.

Debugged actual failures:send() initialized reactor outside runtime (fixed1614f6f);
Windows accepted mock sockets inherited nonblocking mode,WouldBlock closed the
fixture and yielded Io (diagnosed759feba,fixed d94c514). No skipped assertion,
retry,timeout relaxation,dependency downgrade or audit waiver. Resolver diagnostics
and native test diagnostics preserve failure statuses;temporary resolver removed.

Batch implements native credentials and an HTTP/SSE candidate with real local
fault tests;Backend2 is STILL INCOMPLETE/live registration blocked. Known gates:
Linux DBus preallocation,DNS/TLS/teardown hard cancellation and bounded blocking
resolver resources,upstream-copy/native-prompt/latency review,exclusive owner/
recovery/active-key revocation/native send-stop-events. Installed-app smoke and
native notice/SBOM/compliance still required before release. PR2 draft,no merge/
release/deploy,UI/send unchanged. Follow-up evidence commit docs-only.

## Backend2 continuation — bounded caller cancellation / transport workers

User asked to push first;git push confirmed be01290 already current on remote,
working tree clean before new work. Continue on same branch/draftPR2,no merge.

Refactor HTTP so caller never owns/drops/joins a Tokio runtime. A fixed global
4-slot worker pool owns client/TLS setup,DNS,stream reads and teardown. No pending
queue beyond one handoff to an idle slot,no automatic retry/replacement worker;
all slots blocked→provider_unavailable. Runtime blocking helpers capped2per slot.
Frames bounded4;producer backpressure checks original deadline/own abandon flag.
Consumer recv_timeout polls25ms and checks Control before/after. Stream Drop only
sets its own abort flag,does not cancel shared turn Control or join any worker.
Client creation is deferred to worker too. No manifest/lock/workflow/UI/IPC change.

Adds10 regressions:pool saturation/no queued retries,blocked initialization,
actual Runtime::drop waiting for a blocked spawn_blocking task,header/body caller
cancel,nonjoining Drop,backpressure exit,shared-Control success semantics,panic/
same-thread reuse,disconnect/frame ordering and sync API invoked in async caller.
Test fixtures use isolated pools;production uses one fixed global pool only.
WASM parse/format and Prettier/diff PASS,not local Rust. Real tests/Clippy/native
checks PENDING new-source CI. Prior be01290/48487642828 ALL5 predates this refactor.

This bounds USER-VISIBLE wait/drop and retained worker count,NOT forced termination
of OS resolver/TLS calls. Noninterruptible work may outlive the caller and hold a
slot until it returns;capacity is deliberately not recycled early. Native key
store preallocation/prompt/latency,upstream-copy hygiene,exclusive ownership/
recovery/revocation/IPC-events remain gates. No live provider registration/send,
Backend2 not complete. Native installed-app smoke/notices/SBOM still before release.

### Fixed-worker source CI result

b7dcab2/run48491255701 ALL5 SUCCESS,API verified+watcher0.10new regressions pass
(28HTTP/worker/zeroize tests now),60chat/4doctests,Windows+Linux native credentials,
locked audit/fmt/Clippy/frontend checks/packages/artifacts/lock guards all pass.
No dependency/lock/workflow/frontend/native IPC change;new source only transport
worker isolation plus tests. Caller no longer joins TLS/DNS/runtime destruction;
4fixed slots fail unavailable under saturation,2blocking helpers per runtime,
4frames bounded. Stuck native work HOLDS slot;no claim of forced OS termination,
immediate wire abort,global revocation or unrestricted async-safe UI invocation.
App shutdown/native memory/owner-recovery/IPC gates remain;send disabled,PR2 draft.
Evidence follow-up is existing docs/README only,not a new report/source change.

## Backend2 large continuation — owned recovery / scoped revocation (CI pending)

Implementing on same active branch after user “Lanjutkan dengan batch besar”.
No frontend/send/IPC/startup activation,dependency/manifest/lock/workflow changes.

- `ChatRuntime::open_owned` gets a std OS exclusive sidecar lock BEFORE DB creation,
  migration or orphan recovery. Legacy `open` holds shared lock and never recovers;
  both modes conflict with exclusive owner. Sidecar never truncated/unlinked and
  contains no PID/secret. Canonical DB path handles normal/symlink aliases;trusted
  protected local app-data directory required. This is cooperative ownership,not
  protection against raw Storage/SQLite,hostile replacement,hardlink aliases or
  network filesystem semantics. Desktop-wide startup ownership not yet wired.
- Every worker keeps Arc ownership through actual exit,including after runtime
  Drop/shutdown. Shutdown closes admission+cancels,never joins or reports that
  native work died. Recovery is atomic,fails closed,only runs after exclusive lock;
  low-level global recovery method is now crate-private. No PID/age-based stealing.
- Turn-worker catch_unwind converts ordinary provider/stream/drop/sink panics to
  backend_failed acknowledgment with ID-targeted interruption/release,no false
  terminal success. Persisted terminal state is not undone by later Drop/sink
  faults. Does NOT suppress/redact process panic hook,handle abort/double panic or
  forcibly kill blocked providers. Panic diagnostics remain activation gate.
- Vault serializes same-instance reads/mutations and invalidates origin generation
  BEFORE replace/delete attempts,even failed/uncertain writes. Existing leases
  reject revoked key access;already-built HTTP headers/worker+caller controls share
  generation guard. revoke_all is explicit before future config mutations. Fresh
  resolve still reads actual native state,no write retry/cached success. Not global
  cross-vault/external revocation or erasure of in-flight OS/HTTP secret copies;
  centralized config/lifecycle/IPC coordinator remains to wire before activation.

Adds integration regressions for actual child-process exclusive/shared lock conflict,
real process exit without destructors/recovery preserving partial+terminal history,
lock before DB create,atomic recovery fault rollback,noncooperating worker ownership,
shutdown admission,canonical aliases/unsafe sidecars,provider/sink panic acknowledgment,
failed mutation/scope revocation. Unit tests cover real loopback header cancellation,
buffered text/Done rejection and real vault→constructed HTTP header token propagation.
Local SQL23/frontend13/lint/typecheck/format/diff PASS;WASM Rust syntax/format PASS.
Rust compiler/tests/native packaging PENDING new-source CI,not claimed from prior runs.
Backend2 incomplete;PR2 stays OPEN DRAFT,no merge/release/deploy. Installed-app smoke,
full native notices/SBOM/compliance remain before release,not passed.

### Ownership review follow-up (pending CI)

While source925bbf8 CI is running,review found that HTTP pool work may outlive the
turn worker acknowledgment. Retaining ownership only on RuntimeInner would release
it too early after runtime Drop. Bind a separate Arc<File> lease into turn Control:
all clones,including HTTP Frames/JobControl,keep the OS lock through actual teardown.
No Arc<RuntimeInner> in Control,so no active-map ownership cycle. Add a regression
retaining a detached transport Control beyond successful turn acknowledgment and
runtime Drop:exclusive re-open must stay busy until that last clone is dropped.
This is a conservative lease,not evidence that native work has been killed.

Initial source925bbf8/run48494044518 ALL5 SUCCESS,API exact-head/all5 verified and
watcher exit0. Includes72chat integrations and32HTTP/worker/zeroize unit tests
plus unchanged compile-fail/native/frontend/audit/Clippy/packages/lock guards.
The ownership-lease review follow-up below is additional source,NOT yet covered
by that run. No claim of global app lifecycle/IPC activation.

### Large batch source + retained-ownership fix verified

fe81e4dc5fa4fde5cc69b17d0bde985223df7d22/run48495004091 ALL5 SUCCESS,
API exact-head/required native credential steps verified and watcher exit0.
73chat+32HTTP/worker/zeroize+4doctests;17new tests vs preceding batch. Native
Windows/Linux credential tests,fmts/strict Clippy,locked fetch/pinned audit,
SQL23/frontend13/browser5,deb-AppImage-NSIS artifacts/lock guards all PASS.
Initial925bbf8/run48494044518 also all5,but only fe81e4d includes Control-owned
file lease through detached HTTP work. No source/lock/workflow change in upcoming
evidence-doc follow-up. README/backend/acceptance now distinguish current scope
from historical metadata/snapshot-only descriptions. Backend2 still incomplete:
no startup/IPC/send activation;central config/vault coordination,secret-safe
panic/abort/spawn/native latency/memory/OS fault gates remain. No merge/release.

## Backend2 next large batch — desktop owner/coordinator/native polling (pending CI)

User “Gas lagi batch besar”. Same branch,no merge/release. Existing source only;
no dependency/schema/lock/new report/module file. Live adapters remain disabled.

- Desktop startup now constructs the owned Coordinator BEFORE its app SQLite
  connection,so migration/recovery cannot precede lock. Local app-data final
  symlink/reparse/non-directory rejected;Unix app-owned directory tightened0700.
  Windows inherited app-data ACL/ancestor/local-FS policy still needs review;
  no adversarial filesystem or arbitrary raw-SQLite ownership guarantee.
- Coordinator privately owns runtime/vault/factory. Serialized try-lock management
  gate revokes epoch+cancels active work BEFORE config/key mutation;failed/uncertain
  mutation blocks fresh admission until an explicit later successful mutation.
  Stop/poll/shutdown bypass that native-operation gate. No key+DB atomicity claim.
  Control guard preserves epoch and ownership through detached transport clones.
- Native commands:provider_status,set/clear_provider_config,start/stop/poll/ack turn.
  Build manifest+local main-window ACL updated. No IPC key,URL,provider,path,timeout
  or activation flag. Native factory is FIXED DisabledTransport with unavailable
  store;start returns provider_unavailable BEFORE key read/input/ticket insertion.
  Metadata commands do not enable live HTTP or UI send. No frontend bridge/UI edit.
- Pull-based events avoid per-turn forwarder threads/unbounded webview push queue.
  Max4tickets INCLUDING completed-unacknowledged,64frames/ticket,32events/poll.
  Actual worker result cached until explicit ID-scoped ack;early ack fails busy.
  Queue overflow cancels without blocking;history/result authoritative,events may
  omit terminal. Dropped/forgotten tickets consume quota rather than auto-recycling
  live work. ExitRequested/Exit closes admission+requests cancel without join.

Adds14coordinator Rust regressions(real runtime/SQLite,injected synthetic store/
factory),plus native startup path tests1Windows/2Unix. Cover disabled preflight,
owner/recovery,config/key revocation/failed mutation/blocking native operation,
bounded ticket/poll/overflow,ID-scoped ack/stale stop,detached epoch+owner retention,
corrupt/absent metadata/key,no key payload,static native manifest/ACL consistency.
Static handler/ACL checks and native compilation are NOT installed-app IPC E2E.
WASM Rust syntax/format+Prettier/diff pass;real Rust/Clippy/native CI PENDING.
Backend2 incomplete:real OS read/preallocation/latency/copy/diagnostic gates,
actual native IPC/manual installed-app smoke/full notices/SBOM still outstanding.

### Coordinator review / first CI failure

4fc657d/run48512418951:Linux headless/native+frontend PASS,both Windows jobs FAIL
one new coordinator overflow fixture(86/87chat pass):expected cancelled,got failed.
Available bounded annotations do not include row.error_code;full log egress failed.
Failure is consistent with short5s deadline over64durable SQLite commits;existing
buffered-runtime overflow test already documents Windows fsync and uses90s/120s.
Align ONLY the new write-heavy queue fixture with those existing bounds and add
error-code assertion diagnostic. No production timeout/storage durability/queue
capacity/assertion/cancellation-deadline gate changed. No test ignored or retry.
New-source Windows results still required;do not call initial run all5 green.

Review also adds shared shutdown token to all coordinator guarded Controls. This
revokes detached completed-turn work even when active_count0 or management mutex
is occupied,without acquiring that mutex. Existing detached epoch/owner regression
now exercises BOTH config mutation and shutdown. New source needs fresh CI.

### Coordinator/native polling source verified

5e271ddd2cb91f71bfe5ab2a5a1f0f43507dffa0/run48513368760 ALL5 SUCCESS,
API exact-head+required native credential/audit/Clippy/packages/artifacts/lock steps
verified;watcher exit0.87chat(14new coordinator tests),32HTTP/worker/zeroize,
4doctests;1Windows/2Linux new startup path unit cases. Actual native stores,
SQL23/frontend13/browser5 and locked fresh audit/packaging all PASS. Local Cargo
still absent;Rust evidence is remote. New fixture budget alignment passed on both
Windows lanes;initial error code/root cause not proven beyond recorded state fail.
No product timeout/assertion/storage-durability/queue gate bypass.

Startup owner/coordinator/native metadata/start-stop-poll-ack now IMPLEMENTED,
not live-activated. Production DisabledTransport/UnavailableCredentialStore,UI send
still disabled. Current README banner/backend/acceptance updated to remove stale
metadata-only/no-IPC claims;historical checkpoints retained and labelled. Existing
reports only,no new module/dependency/schema/lock/workflow/frontend files.
Actual installed IPC/platform smoke/Windows ACL/native-memory-latency-copy/OS fault/
panic diagnostics and release notices/SBOM gates remain. PR2 OPEN DRAFT,no merge/
release/deploy. Final docs-only head will be revalidated separately.

## UI revision 05 — floating paper-fold workspace (2026-12-09)

Implemented the approved reference layout while retaining TRULEK colors and
CHAT / TERMINAL / PENGATURAN navigation. Initial center stays blank. Independent
bottom-left project navigation and bottom-right context panels start folded,
reserve grid space when open, and resize by pointer or arrow/Home/End keys.
Paper-fold transitions respect reduced motion; hidden controls are inert; Escape
closes and restores focus. The bottom composer follows the remaining center width,
with project/context above its local-memory draft. Project browsing/file reading
reuse the existing bridge. Session history and Changes/Preview/Activity are honest
unavailable placeholders; sending, attachments, model selection, Terminal and
Settings remain disabled. No backend, IPC, dependencies or lockfiles changed.

Verification: build/typecheck, lint, format, 14 unit tests, seven Playwright tests,
ID/EN and compact-layout Axe checks, no remote runtime requests, npm license check,
and npm audit (zero vulnerabilities) pass. Browser regression includes independent
folds, draft retention, pointer/keyboard resize, opposite-panel stability after
viewport clamping, 900×640 non-overlap, focus/inert and reduced motion. Screenshots
were captured locally and reviewed; they are synthetic web-preview evidence, not
native desktop or live-agent proof. Native/manual release gates remain unchanged.

## UI revision 06 — paper crumple, no header box (2026-12-09)

Applied the user's correction: paper is squeezed/crumpled rather than hinged or
folded. Both panels animate through irregular silhouettes, nonuniform compression,
wrinkled content displacement and transient crease lighting toward their bottom
corner; reopening reverses the material effect. At rest filters/clipping are absent
for crisp text and usable resize handles. Initially closed panels do not animate;
reduced motion removes the effect. Independent resize/inert/Escape behavior remains.

Removed the header container and all upper-right controls. CHAT / TERMINAL /
PENGATURAN now belongs directly to the center canvas; TRULEK bird/wordmark and
language selector moved into the sidebar. No palette/backend/provider changes.
Local build/typecheck/lint/format, unit14 and browser8 pass, including ID/EN Axe,
no remote runtime requests, jagged mid-animation shape, rapid reversal, sidebar
branding and header removal. An actual Chromium UI recording was exported as
`artifacts/trulek-paper-crumple.gif` (1100×720, 81 frames, 25fps motion segments,
looping with reading pauses); generated frames/GIF stay outside Git. This is web
preview evidence, not native desktop/live-agent validation. No merge/release.

## UI revision 07 — panel/toggle overlap fix and readable captures (2026-12-09)

Reproduced the reported sidebar-icon interaction with the right context panel
already open. Two distinct visual failures were confirmed by failing browser
regressions: animated material could paint beyond its shrinking grid track, and
fixed corner buttons could overlap the composer after a single panel shifted it
sideways. Each card now has an overflow-clipped reserved slot with inner/outer
14px gutters; resize handles/focus stay reachable. The composer and footnote stay
above the fixed corner-button row at all desktop widths. The minimum-width budget
matches the 560px horizontally scrollable canvas. Paper crumple is retained.

Added pixel comparisons of the composer with/without panels AND toggles at five
points in five open/close actions, at 900px and 1100px. Also assert both corner
buttons keep their exact geometry throughout. These checks failed before the
corresponding fixes and now pass. Build/typecheck/lint, unit14 and browser10
(including existing resize/focus/inert/reduced-motion and ID/EN Axe) pass. Native
installed-app/performance/live-provider validation is still outstanding.

Capture names now use `TRULEK - R07 - <Tampilan>.png`; older Drive R04/R06 images
and the R06 GIF were renamed in place without deletion or content replacement.
A fresh R07 UI GIF (121 frames, 1100×720) and representative screenshots were
captured for the same trulek-ss folder; these are synthetic web-preview evidence,
not native desktop proof. No backend/IPC/dependency/lock changes or merge/release.

## UI revision 08 — smooth expansion from corner icons (2026-12-09)

Replaced paper crumpling with the approved icon-anchored expand/collapse. Both
cards grow upward/inward from their own SVG icon center and shrink back there.
Removed SVG turbulence/displacement, crease overlays, rotation/skew and crumple
keyframes. Continuous 440ms ease-out CSS transitions share the grid's timing;
retargeting during motion preserves the current pose rather than restarting.
A quiet 52px closed icon rail keeps the final small pose visible inside its slot
without reintroducing composer overlap. Pointer/keyboard resize, inert/focus,
Escape, reduced motion, TRULEK palette and headerless navigation remain intact.

Build/typecheck/lint, unit14 and browser11 pass. New tests verify both transform
origins against actual SVG icon centers, no pose jump on reversal, and distortion-
free intermediate scaling. Existing pixel overlap regression at 900/1100px,
resize/draft/focus and ID/EN Axe checks still pass. Actual Chromium recording:
`TRULEK - R08 - Animasi Expand dari Ikon.gif` (1100×720, 139 frames with 20ms motion
sampling and reading pauses). R08 screenshots use the same readable names. These
are web-preview evidence, not native performance/installed-app/live-provider proof.
No backend/IPC/dependency changes or merge/release/deploy.

## UI revision 09 — aligned baseline and unified panel controls (2026-12-09)

Aligned the composer card with both panel bottoms; the local-draft footnote sits
outside that baseline so wrapping does not move the card. Borderless toggle icons
occupy each open panel's footer below its separator, with no background/shadow or
nested button box. The same control nodes remain mounted to preserve focus and
smooth animation anchors. Labels disappear from BOTH controls whenever either
panel is open; a closed panel's icon remains accessible in its corner. Removed the
duplicate context-header close control. Unboxed folder actions, project/file rows
and search field; selection remains visible through text color/underline, and
keyboard focus rings remain. Panel outer borders and composer surfaces retained.

Build/typecheck/lint, unit14 and browser13 pass. Added 900/1568px coverage for all
panel combinations, exact bottom alignment, icons within footer bounds, icon-only
states and transparent/borderless panel content. Existing 900/1100px animated
pixel-overlap, actual SVG-anchor/reversal, resize, ID/EN Axe and reduced-motion
checks pass. Fixed a test race by waiting for the existing React viewport clamp
before recording a resize baseline (no product resize assertions removed).
R09 screenshots and an actual UI GIF were captured outside Git with readable names.
No backend/IPC/dependency changes; native/manual/live-provider gates unchanged.

## UI revision 10 — remove footer dividers, floating Settings, supplied logo

Removed the actual internal separator borders above both panel footers and above
the sidebar language/folder region (the remaining R09 issue identified in the
user's crops). Outer panel frames, footer icon placement, shared composer baseline
and reserved-space/resizable panel animation remain unchanged.

Settings now opens as a native top-layer modal over chat without reflow. It has a
persisted ID/EN preference, safe in-dialog save errors, Tab/Shift+Tab wrapping,
background inertness, Escape/close/outside-click dismissal and trigger focus
restoration. Closing preserves the chat draft and panel state. Reduced motion is
respected. Agent/model settings remain explicitly unavailable, not fake controls.

Replaced the hand-drawn mark with the owner-supplied silhouette from
`trulek-logo/trulek-bird-mark.svg`; geometry retained, sage palette applied.
Sidebar and favicon share the SVG; configured desktop PNG/ICO assets were rebuilt
with the Tauri icon tool and palette framing. Notices no longer claim original
artwork or an unverified MIT grant; artwork redistribution terms remain a release
check.

Build/typecheck/lint, unit15 and browser15 pass. Browser coverage includes actual
zero-width footer borders, overlay/no-reflow, focus/inert/draft, dismissal, language,
reduced motion and ID/EN Axe at 900/1568px, plus prior overlap/resize/reversal tests.
R10 screenshots captured from Chromium outside Git. No backend/IPC/dependency
changes; native installed-app/manual/live-provider gates remain outstanding.

## UI revision 11 — quiet sidebar bottom row

Followed the supplied sidebar reference: removed the sidebar language selector and
redundant bottom folder action. A single borderless gear-and-label Settings shortcut
now shares the bottom footer with the collapse control, without separators or a
nested card. Folder access remains in the project heading/composer; language stays
available in the floating Settings dialog. The CHAT/TERMINAL/PENGATURAN navigation
is retained, including Settings access when the sidebar is closed. Both entry
points restore focus to the actual invoking button. Existing panel animation,
resize, baseline and draft behavior are unchanged.

Build/typecheck/lint/format and unit15/browser17 pass. New compact/wide footer tests
check absence of the selector/duplicate action, footer bounds, no control overlap,
borderless appearance, dialog access, saved language, focus restoration and draft
preservation. R11 Chromium screenshots are web-preview evidence, not installed-app
or live-provider verification. No backend/dependency changes or merge/release/deploy.

## UI revision 12 — Settings only in top navigation

Removed the duplicate sidebar Settings shortcut as requested. The footer retains
only its existing stable collapse control; no language picker, folder duplicate,
separator or new box. Floating Settings remains accessible from PENGATURAN in the
top/center navigation, with language persistence, focus restoration and draft
preservation unchanged. The supplied settings reference is recorded as a future
layout direction (section navigation plus detail area); its full layout and
unimplemented features are not claimed as implemented in this revision.

Build/typecheck/lint/format, unit15/browser17 pass, including compact/wide checks
for a single Settings entry point, empty sidebar footer content and the existing
collapse icon bounds. Native/manual and live-provider release gates are unchanged.

## R13 large batch — sectioned Settings, provider metadata and local session UI

Implemented the supplied settings direction as a floating two-column workspace:
searchable section navigation and scrollable General, Provider & Model, Connection
& Security and About details. Section changes reset detail scroll. The modal stays
over chat with no layout reflow; focus wrapping includes search/form fields and
returns to either top navigation or the composer model shortcut. Locale persistence,
reduced motion, panel baseline/animation, sidebar cleanup and unsent drafts remain.

Connected the frontend to existing native commands (no new IPC authority):
`provider_status`, `set_provider_config`, `clear_provider_config`, `create_session`,
`list_sessions`, `list_turns`. Provider presets are only OpenAI/DeepSeek, with
backend-owned fixed origins. Model IDs mirror the backend's conservative 128-byte
ASCII grammar. Save/clear only report success after status readback; failed or
uncertain writes invalidate displayed status, preserve editor input and show safe
localized errors. Unsaved edits survive section/modal changes. Clearing metadata
explicitly does not claim to delete OS credentials. Refresh reads local status,
not a remote connection test. Status/metadata never enable Send.

Replaced the session placeholder with user-created/read-back local sessions,
explicit `read_only` creation, title validation, active-project/projectless scope,
refresh/pagination and plain-text stored turn history. New sessions contain no
fabricated assistant replies. Scope/selection tokens reject late responses;
create admission is single-flight. Pagination advances backend offsets even when
rows deduplicate. Display limits are 250 sessions and 200 turns / 2 MiB history
text; continuations use returned ordinals (including short byte-bounded pages).
The explicit sample preview mirrors metadata/session operations in isolated memory,
never localStorage or network, and resets on reload. Native persistence is wired
to existing SQLite commands, not certified by browser fixture tests.

Verified locally: build/typecheck/lint/format/diff, **28 unit tests**, **23 Chromium
E2E tests**, SQL23 and npm runtime-license inventory. Coverage includes all four
settings pages with ID/EN Axe at 900/1568px, model validation/save/discard/clear,
no remote settings requests, projectless/project session separation, draft/focus,
late request races, safe text/error rendering, paging and count/byte limits. R13
screenshots are actual web-preview captures outside Git, not native proof.

**Not finished:** API-key input, native key-store/HTTP activation, provider/model
verification, Send/stream/Stop UI and live chat. Production still installs
UnavailableCredentialStore + DisabledTransport, with no secret IPC. Existing
native credential allocation/prompt/latency, Windows ACL, installed-app IPC/manual
and release-compliance gates are not bypassed. Local Cargo remains unavailable;
this batch changes no Rust, native policy, permissions, migrations or dependencies.
No merge/release/deploy. This closes the Settings-metadata/session UI slice, NOT the
full live-connection/chat plan.

## R14 — blank sessions and quieter copy

Completed the requested empty-session correction: a selected zero-message session
renders no timeline markup after loading, not even a history title, icon or note.
Real stored messages, loading/errors, refresh/retry and nonempty-history controls
remain. Creating and switching sessions preserves the unsent draft and disabled Send.
Removed repetitive session-scope/empty-list prose, the generic Settings introduction,
a duplicate About storage note and the repeated composer draft footnote (draft
lifetime remains available as a field tooltip). Kept preview, connection, security
and error disclosures. Removed unused locale keys/styles; no native/backend changes.

Local validation: build/typecheck/lint/format/diff, **29 unit / 23 Chromium E2E**,
SQL23 and runtime-license inventory pass. Regression tests cover new and existing
empty sessions, switching from real history, safe errors and 900/1568px scopes;
Settings accessibility checks still pass in both locales. R14 web-preview captures
are local ignored evidence, not native screenshots.

Previous R13 CI48546438641 is **not all green**: frontend, both native packaging
jobs and Windows headless pass; Linux headless fails at chat.rs:2088 in
`owned_runtime_excludes_shared_and_exclusive_instances_before_recovery` with
unexpected `busy` (86 pass, 1 fail). Annotation inspected; cause not established.
Do not mark native/backend CI complete or weaken its assertions. Follow-up diagnosis
and current-head CI remain outstanding. No merge/release/deploy or live activation.

## R15 — investigate intermittent ownership busy and retain worker safety

R14 CI48548215514 headless Linux/Windows and frontend pass (native packaging was
still running when inspected). This does not erase the R13 intermittent failure.
Reproduced a matching close-only inherited-descriptor lock lifetime on Linux;
explicit unlock permits immediate reacquisition while the duplicate stays open.
Original CI scheduling is not proven. See backend.md for the mechanism and limits.

Implemented an Arc-owned explicit-unlock guard at the existing runtime/Control
lease boundary. Unlock occurs only on the final lease drop, including failure
paths before runtime construction; active/detached worker Controls retain their
locks. No timeout/retry policy change or weakened assertions. Added two
synchronization-free duplicate-descriptor/control-clone regressions and retained
existing real-child and stuck-worker tests. CI48548984213 at a4460b2 now passes both headless Windows/Linux jobs
(canonical fmt/full tests/strict Clippy/lock guard) and frontend. Native Linux also
passes tests/Secret Service lifecycle/Clippy/audit/deb+AppImage packaging; native
Windows passes tests/credential lifecycle/Clippy/audit/NSIS packaging. **All five
jobs SUCCESS** on source a4460b2, including artifact uploads and lock guards.
This result is for that source, not a subsequent documentation-only run.
Local build/typecheck/lint/format, unit29/browser23/SQL23/diff
pass. Local Cargo remains absent. No live provider/secret IPC, merge/release/deploy.

## R16 — work backend and frontend together: turn lifecycle

Finished the renderer gap for existing native start/stop/poll/ack contracts and
added bounded non-consuming pending-ticket discovery on both sides. Reviewed and
retained the initial unfinished workspace draft, then fixed completion/history
races, independent pagination cursors, pre-commit double admission, stale Stop
replies and retry controls while another session/file is visible. New sessions
remain blank; no onboarding copy or simulated production response was introduced.
See backend.md for detailed contract, bounds and recovery limitations.

**Local verified:** build/typecheck/lint/format/diff, 44 unit tests, 25 Chromium
browser tests (including injected lifecycle + Axe at 900/1568px), SQL23 and license
inventory. **Pending at source publication:** Rust canonical fmt/full tests/Clippy,
Windows/Linux native validation via CI; local Cargo remains absent. Browser
synthetic IPC is not installed-native/live-provider evidence. Production adapters
remain unavailable/disabled and Send is not live. No merge/release/deploy.

### Acceleration approach / next vertical slices

1. Reuse backend primitives and pair each exposed command with UI + contract tests;
   avoid another backend-only/frontend-only waterfall and do not rewrite working
   shell/panels. This batch closes that gap for turn control/recovery.
2. Secure credential management next: native boundary + replace/delete/status UI
   together, keeping keys out of SQLite/browser persistence/logs, with uncertain
   outcomes and OS-store latency/allocation reviewed before activation.
3. Explicit live transport admission + honest provider checks + installed-native
   end-to-end Send/stream/Stop; do not equate metadata or construction policy with
   verified connectivity. Keep the disabled default until gates are demonstrated.
4. Add coding tools/terminal as separate bounded vertical slices, not one huge
   unauditable activation. Manual platform smoke/compliance stays before release.

No calendar ETA is claimed from UI/fixture progress: remaining OS/security/live
checks are material work. Run independent tests together and report completion
per working slice; update these existing docs rather than creating new reports.

R16 final CI evidence: **cec9702 / CI48557221099 ALL5 SUCCESS**: both headless
Windows/Linux jobs, frontend and both native platform jobs. Canonical Rust fmt,
full tests (including pending-ticket discovery), strict Clippy, OS credential
lifecycle tests, dependency audit, platform packages/artifacts and lock guards
pass. This supersedes the publication-time CI-pending note for that exact source;
it does not certify later docs-only CI, installed-native/manual operation or live
inference. No merge/release/deploy; secure credentials and activation remain next.

## R17 large backend + frontend batch — credential management only

Implemented Windows write/delete-only native credential management with matching
Settings controls, capability/error contracts, dedicated narrow ACL, revocation
path and tests. Actual desktop constructor now uses ManagementCredentialStore
(read always unavailable) + DisabledTransport; full native reads/inference remain
gated. Linux is explicitly disabled pending DBus/prompt review, not silently
activated to make UI appear complete. See backend.md for the security limits.

Masked uncontrolled input is cleared on send/close/preset or section changes;
no React key state/readback/browser persistence. Fixed preset, 2560-byte ASCII
limit, explicit deletion confirmation, capability revalidation, unknown-result
warning/no auto-retry, and metadata-operation exclusion are implemented. OS write
acknowledgment never claims the key or connection is verified. Existing blank
session, draft, panel/focus and language behavior remains covered.

Local build/typecheck/lint/format/diff, **unit50/browser29/SQL23/licenses PASS**.
Native/Rust CI is pending at publication (no local Cargo). Added isolated Windows
wrapper lifecycle assertions and generic fail-closed/read/validation/SQLite tests;
only CI can execute these Rust/native changes. Remaining Linux gates, live key
reads/transport, real-provider/installed-native manual tests and release/security
checks are still unfinished. Existing docs updated; no merge/release/deploy.

R17 verification update: **354e22f / CI48560580922 ALL5 SUCCESS**, including
Windows management wrapper OS lifecycle, full Rust/native tests/canonical fmt/
strict Clippy, frontend and both platform audits/packages/artifacts/lock guards.
A visual review caught the browser-default password styling; the follow-up reuses
existing model-field styling and passed build/format/diff plus four focused
ID/EN/size credential browser contracts. This CSS/docs follow-up has separate CI;
no backend Rust changed after the verified source. Local source evidence remains
unit50/browser29/SQL23/licenses; no actual user key was used in any test.

## R18 — pre-merge audit and evidence

Reviewed the whole PR boundary: desktop startup/ownership and ACL/command manifest,
coordinator/runtime revocation and bounded HTTP workers, credential adapters and
Settings mutation lifecycle, session/turn IPC reconciliation, CI and notices.
Production remains ManagementCredentialStore + DisabledTransport: Windows key
write/delete only, no reads/inference; Linux management stays gated. This is a
mergeable foundation, not completed live chat or release approval.

Audit remediations: discard now clears any nonempty credential field, including
invalid/whitespace input, with a regression test and no IPC. Exact-head e078479
CI48561837486 failed Ubuntu native because the 100ms header-timeout fixture
required a TCP connection even when the deadline expired before connect; the
other four jobs passed. Replaced that assumption with a stoppable bounded fixture,
synchronized cancellation/revocation after actual request receipt, and an explicit
expired-before-connect regression. Kept product deadlines and <900ms assertions;
body timeout starts after headers. No product transport change, ignored test,
CI retry or gate bypass. Canonical Rust fmt/tests/Clippy require the new-head CI.

Local audit validation: **51 unit / 29 browser / 23 SQL**, build/typecheck/lint/
Prettier/diff and 274-package license inventory PASS. No local Cargo available.
Final exact-head CI and merge status are recorded in PR2, not inferred from R17.

R18 screenshots saved to existing Drive `trulek-ss`:

- [Blank-session web preview](https://drive.google.com/file/d/1f0phnqnJHBYORLYVmAVfq0WIuIMVYGvS/view).
- [Windows credential synthetic IPC](https://drive.google.com/file/d/1Vt-i2Un_7MADPoyBD4rhNv3Rkj1rQ6TT/view).
- [Linux gated synthetic IPC](https://drive.google.com/file/d/1iCnZvZ7yv68zAoUmtroYTzqf4TdXGx75/view).

Credential screenshots are visibly watermarked synthetic, not installed-native
evidence; no actual key used. User authorizes merge after completed audit and
passing exact-head CI. No release/deploy/tag/branch deletion authorized.

## R19 — Provider & Model / API Key / Fetch models

Implemented user-requested naming and explicit model fetching. API Key replaces
ambiguous OS-credential labels; provider selection now precedes key management,
model fetch and model selection/manual entry. ID/EN loading, empty, safe auth/
network/error, selection-without-auto-save and no-auto-fetch/retry are covered.

Windows-only saved-key catalog reads are newly enabled behind a separate narrow
permission; inference reads/DisabledTransport and Linux gates remain unchanged.
Fixed GET /v1/models, one coordinator admission, shared bounded HTTP pool, 15s
deadline/revocation/retained ownership, 1MiB/1024-row/128-byte ID bounds. See
backend.md for trust/copy/latency limits. No conversation leaves via this path.
No claim of real-provider, installed-native or tool-capability verification.

Local unit57/browser29/SQL23/build/typecheck/lint/format/diff/licenses PASS; npm
audit reports zero vulnerabilities. Initial tests failed only on obsolete label
expectations/new selector/typecheck setup; corrected and rerun, not suppressed.
Rust/native canonical verification requires exact follow-up CI (no local Cargo).
Main's PR2 squash was merged into the same working branch before these changes;
no branch switch, rewrite, deletion, release or deploy. Final CI/audit/merge
evidence belongs in the follow-up PR, not the historical R18 run.

R19 captures uploaded to existing Drive trulek-ss, all visibly marked synthetic
IPC (real Chromium UI, no installed-native/live-provider claim, no key):

- [Provider/API Key ID](https://drive.google.com/file/d/12x6r8qr9AaFsXmh0hRSs-2GHfRLURPdi/view)
- [Provider/API Key EN](https://drive.google.com/file/d/1x8xfib-W2-kwn4kcuQ929WbpV-9EpAVQ/view)
- [Fetched model selection ID](https://drive.google.com/file/d/1OidQ1JHw_JTN97uAqkATMQa5cheUEjsU/view)
- [Fetched model selection EN](https://drive.google.com/file/d/1NA4zgvU-VonwsMme7Fx24R_oGYNzd9Js/view)

R19 feature-source verification: **f0e6f98 / CI48572573097 ALL5 SUCCESS**.
Exact SHA and required native tests, Windows catalog-read lifecycle with inference
read still rejected, Linux isolated lifecycle, audits, packages/artifacts and
lock guards verified through the API; watcher exit0. Canonical Rust fmt/tests/
strict Clippy pass. Final audit corrected one remaining Indonesian auth error
label to “API key”; no Rust/transport behavior changed. The label/docs follow-up
requires its own exact-head CI before merge; PR3 records that final result.

## Project file context — explicit read-only slice

In native desktop, open a text file under the active project and choose **Ask about
this file**. This stages one snapshot from the existing native reader and fills
an empty draft with a question asking the model to name the relative path. Review
or remove the attachment before pressing Send in a session for that project.
Changing project or switching to projectless sessions discards project context.
Normal attachment count and byte limits apply. Filename checks are not secret
scanning; the user must review content before sending. Sent file content goes to
the selected provider and is stored with the prompt in local chat history.

This does not add model-directed tools or new native permissions. The UI test uses
an injected native bridge; it does not prove installed desktop or live provider
behavior.
