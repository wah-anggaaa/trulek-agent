# Slice 1 acceptance checklist

Date: 2026-12-09. See [progress](progress.md) for actual results. A checked frontend item does not certify the native backend.

## Current publication / audit gate

[Draft PR1](https://github.com/wah-anggaaa/trulek-agent/pull/1), user requires audit
before merge. [CI48388527843](https://github.com/wah-anggaaa/trulek-agent/actions/runs/48388527843)
at dc6c2e8 supersedes historical unrun statuses below.

- [x] Linux/Windows headless core tests (including chat34), cargo fmt, strict Clippy.
- [x] Linux/Windows native-feature cargo tests and strict Clippy steps.
- [x] Dependency gate passed after updating rusqlite0.43.0/rfd0.18.0; no waivers.
- [x] Frontend pipeline, Linux deb/AppImage and Windows NSIS bundling passed.
- [x] Retrieve/hash-verify/structurally review and commit genuine Cargo.lock; switch CI to locked-only.
- [ ] Manual native/install/restart smoke (NSIS/deb/AppImage builds passed).
- [ ] Separate full audit and user review before any merge. Keep draft until gates met.

Cargo.lock artifact download is blocked by network redirect, not a generated local
lock. Backend1 is NOT complete/merge-ready; do not relabel missing reproducibility
as solved because a bootstrapped --locked command passed. No merge/release/deploy.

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

## Native tests written — execution pending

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
- [ ] Read latest locked-only PR1 checks and confirm all required jobs pass.
- [ ] Full audit BEFORE MERGE; manual native smoke and artifact/license review.

Ready for audit is not permission to merge, a smoke-tested installer or completed
live inference. Public repository artifact access applies; do not claim private
bundle storage. No backend2 provider/secrets/HTTP/SSE/IPC feature was activated.
