# Third-party notices

TRULEK's original code and original bird mark are MIT licensed. This does **not** relicense dependencies, fonts, reference screenshots, runtimes, or external services.

## Frontend runtime

`public/third-party-notices.txt` contains the verbatim license texts for the installed JavaScript/font runtime dependencies, including transitives. It is included in the Vite build as a local text file. `npm run licenses` fails on missing license metadata, new unreviewed expressions, missing runtime license text, or stale inventory/notices. Review before accepting any regenerated inventory.

- React and React DOM (Meta and contributors): MIT; https://github.com/facebook/react
- Tauri JavaScript API: Apache-2.0 OR MIT; https://github.com/tauri-apps/tauri
- Lucide React (Lucide Icons and contributors): ISC, with additional attribution/license content as shipped in its LICENSE; https://github.com/lucide-icons/lucide
- Manrope Variable (The Manrope Project Authors, per the supplied font license): SIL OFL-1.1; original font files are bundled locally via Fontsource, not fetched at runtime. https://github.com/fontsource/fontsource/tree/main/fonts/variable/manrope
- Azeret Mono Variable (The Azeret Project Authors, per the supplied font license): SIL OFL-1.1, bundled locally via Fontsource. https://github.com/fontsource/fontsource/tree/main/fonts/variable/azeret-mono

Font copyright/reserved-name wording is retained verbatim in the bundled notices; no font is modified or sold separately.

## Development dependencies

`docs/npm-licenses.md` inventories lockfile package/version/license metadata, including development and platform-optional tools. In particular, axe and Lightning CSS include MPL-2.0 components; their original license/source terms apply. Caniuse data is CC-BY-4.0. These tools are not the React runtime or a new TRULEK platform commitment. Do not assume all npm dependencies are MIT.

This is a metadata/notice gate, **not** a complete legal or vulnerability audit. `npm audit` is a separate check.

## Native dependency review — pending

Tauri (MIT OR Apache-2.0), cap-std/cap-fs-ext (Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT, per the selected artifact), rusqlite, SQLite, rfd, serde, uuid, libc, and their platform/transitive libraries require an exact resolved Cargo inventory and notice review before distribution. The current environment cannot resolve/build the native crate, so no Cargo.lock or completed native SBOM is fabricated. CI runs cargo-deny against resolved dependencies; initial output must be reviewed and Cargo.lock captured before a merge/release gate is considered complete.

No Node/OpenCode/DSH runtime, plugin package, upstream code, reference screenshot, browser profile or external branding is bundled. Raffia was consulted for architecture only; no code/assets were copied. The Perch screenshot remains an external user reference, excluded from Git and application artifacts.
