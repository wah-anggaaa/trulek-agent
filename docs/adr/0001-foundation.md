# ADR 0001 — A native read-only workspace, not a simulated agent

Date: 2026-12-09. Status: accepted for the first implementation by the user's instruction to start. Native validation is pending; this ADR does not certify the implementation.

## Decision

Use Tauri 2/Rust + React/TypeScript/Vite. Implement only folder selection, relative directory navigation, a bounded UTF-8 reader, recent projects and language preferences. There is no agent, terminal, editor, provider, plugin, login, or release functionality in this slice. Originally no placeholder controls were planned. The subsequent user-requested reference-layout revision adds a visual chat shell with disabled future controls; see the amendment below.

Rust owns file I/O and SQLite. React receives project IDs, relative paths, metadata, text and stable error codes. Only the native folder picker grants an ambient root; reopening uses opaque IDs from SQLite, not arbitrary paths from the renderer. The active root is held as a `cap-std::fs::Dir`. Capability-based path resolution, not canonicalize-then-prefix alone, is used for relative file operations. All symlinks/reparse points are conservatively blocked in this first slice; hard links and hostile/mutating OS-level filesystems are not a promised isolation boundary. Windows junction/race tests remain native gate items.

App commands are registered in the Tauri ACL build manifest and granted only to the local main window. No generic FS/shell/dialog JS plugin or remote capabilities are installed. Native dialog strings are OS-localized. File text is rendered as escaped text, never interpreted Markdown/HTML or external resources. No file contents enter SQLite/logs. Unknown OS errors map to generic localized codes.

Limits: 256 KiB per UTF-8 regular file, 2,000 directory entries, maximum 20 recent projects. NUL/control-character/non-UTF-8/binary content is rejected. Nonblocking Unix opens avoid FIFOs after stat/open races. Parent traversal, absolute paths, backslashes, ADS colons and Windows ambiguous trailing dot/space names are denied. Directory capabilities constrain application-mediated access; **this is not an OS sandbox**.

SQLite schema v1 migration runs transactionally against the app's database only. Unknown future schema versions fail closed; there is no destructive migration, reset or workspace import. A canonical path is stored to reopen the project. A replaced project root on subsequent reopening is still an OS-level risk; display the current path and do not claim filesystem identity attestation.

Read-only here means the only implemented workspace operations read data. The three agent session access modes are **not** implemented yet; there is no misleading Workspace/Full host selector. App-local preferences are written normally.

## Preview vs product

A development-only fixture bridge is enabled only by `VITE_ENABLE_PREVIEW_FIXTURES=1` on a Vite dev server. It is explicitly labelled as in-memory synthetic data; it never accesses the host or SQLite. The sample picker is a preview dialog, not a native picker. On a production browser the UI reports native backend unavailable instead of fabricating success. Production output must not contain fixture code.

The browser test suite verifies presentation, request boundaries and bridge-consumer behavior; it does not certify Rust IPC, secure path resolution, SQLite or native dialogs. Native unit/integration/build and Windows/Linux install/run smoke tests are separate gates.

## Dependency/runtime decisions

Tauri 2.13 upstream advertises Rust 1.92 minimum; package MSRV updated accordingly. CI pins Rust 1.100.1 (official latest release observed during inspection) and Node 22.22.3. Cargo resolution/lock and transitive licenses are still pending in this environment; do not declare reproducible native builds until a reviewed lockfile is checked in. The initial CI explicitly bootstraps the lock; replace that step with `--locked` checks after capture/review.

No OpenCode or DSH runtimes are bundled. MCP, Skills, DSH/Cordis, browser, backup and OpenCode remain core v1 milestones, implemented only after prerequisite slices. Keep provider/harness distinctions and normalized backend events when those modules are introduced; do not scaffold unused abstractions now.

## Alternatives and trade-offs

- Reject implementing a broad mocked chat screen: it would not prove native I/O/persistence.
- Reject swapping Tauri for Electron/web backend to avoid missing build tools.
- Reject raw prefix path checks: race and Windows path ambiguity risks.
- Conservatively block even within-workspace symlinks; explicit support can be designed/tested later.
- No web File System Access API as a fallback: it would create a second security/persistence implementation and misrepresent desktop integration.
- No OS sandbox, remote cloud execution, plugin runtime or network service in this slice.

## Amendment — user-requested reference shell (2026-12-09, revision 04)

The user explicitly requested the reference layout first after rejecting the
previous central onboarding. This supersedes the earlier no-placeholder-controls
presentation decision, not the native acceptance or provider implementation gate.
The initial layout now uses a compact header/navigation, a project sidebar, an
empty central timeline, and a bottom composer. The Files panel starts collapsed;
existing workspace browsing remains available and activates it.

The composer accepts an in-memory draft only, lost on reload. Send, attachments,
model/agent selection, Terminal and Settings are disabled, with an explicit
localized agent-not-connected status. There are no simulated messages, sessions,
working/stop indicators, token counts, diffs or provider requests. Branding stays
TRULEK; no source screenshot/assets or reference product copy is shipped. This
is a visual-shell checkpoint, not a completed chat/agent backend or native proof.

## Amendment — backend-first B1 (2026-12-09)

The user explicitly authorized backend-first implementation with mock testing.
A limited stage 2–3 source slice now adds local sessions/turns, schema v2, narrow
session IPC and an internal text-only provider runner. Earlier schema-v1 and
workspace-only descriptions above are historical; see [backend.md](../backend.md)
for the active contract and open gates. No automatic workspace file ingestion,
HTTP transport, credentials, tool execution or production mock is introduced.
Direct SQLite tests execute shared production SQL; they are not a substitute for
Rust mock tests or native validation. Neither stage 1 nor chat is declared done.
