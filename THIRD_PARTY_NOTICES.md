# Third-party notices

TRULEK's original code is MIT licensed. This does **not** relicense supplied artwork, dependencies, fonts, reference screenshots, runtimes, or external services.

The bird silhouette in `public/trulek-mark.svg` and the derived desktop icons was supplied by the project owner from `trulek-logo/trulek-bird-mark.svg`. Path geometry is retained; only palette color and icon framing were adapted. No separate artwork license declaration accompanied the SVG, so its inclusion is not an assertion of original authorship or an MIT grant. Confirm redistribution terms before release.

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

## Native dependency inventory — locked, distribution review pending

Tauri (MIT OR Apache-2.0), cap-std/cap-fs-ext (Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT, per the selected artifact), rusqlite, SQLite, rfd, serde, uuid, libc, and their platform/transitive libraries require an exact resolved Cargo inventory and notice review before distribution. `src-tauri/Cargo.lock` now contains the actual CI-resolved graph: 442 packages, including the local app, with registry checksums. It was retrieved from CI run 48391760203 via a complete hash-verified snapshot, not fabricated locally. The lock source SHA-256 is `4d783660b926f1a81a10dff897bea7c64a76711e7c40910ce21d3438fcc39779`. Direct versions include Tauri 2.13.0, tauri-build 2.8.0, rusqlite 0.43.0, libsqlite3-sys 0.40.0, rfd 0.18.0 and cap-std/cap-fs-ext 4.0.3. The earlier bundled SQLite advisory was addressed by upgrading, not ignored.

CI now uses the committed graph with `--locked` for fetch/test/Clippy/cargo-deny and forwards `--locked` into the Tauri cargo build. Cargo-deny itself is pinned to 0.22.3 and installed with its published lock. Check the current PR checks for the locked-only validation results. Passing that metadata/advisory gate is not a complete legal review: a complete native SBOM, artifact-specific attributions/license texts, bundled system-library review and distribution compliance audit remain necessary before release. Desktop CI bundles are audit artifacts, not a published or smoke-tested release; their access follows this public repository, not a private-vault guarantee.

No Node/OpenCode/DSH runtime, plugin package, upstream code, reference screenshot, browser profile or external branding is bundled. Raffia was consulted for architecture only; no code/assets were copied. The Perch screenshot remains an external user reference, excluded from Git and application artifacts.
