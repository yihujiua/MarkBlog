# AGENTS.md

markblog is a **pure-CLI Rust static site generator** (v0.7.0, 3 external crates). Read `README.md`, `docs/PROJECT_PLAN.md` (especially **A23**), and `docs/ITERATION_PLAN.md` before changing product shape. Old plan sections about `api`/web UI/`ui-overrides.json` are historical and **superseded by A23** — do not reintroduce them.

## Commands

```bash
export PATH="$HOME/.cargo/bin:$PATH"   # cargo is not always on non-interactive PATH
cargo test                              # 42 tests (15 unit in src/tests.rs + 27 CLI in tests/cli.rs)
cargo test --test cli <test_name>       # run one CLI test
bash scripts/ci.sh                      # 8 gates, needs python3; writes ignored build/verify reports
bash scripts/test_emacs.sh              # 8 ERT tests, runs emacs --batch -Q (zero external packages)
bash scripts/release.sh --tag           # after clean commit: version + CHANGELOG + ci -> annotated tag; never pushes
bash scripts/env.sh {test|ci|status|clean|purge|build}   # Docker CLI workflow (one-shot containers)
bash scripts/markblog.sh <args...>      # = docker compose run --rm cli <args...>; serve maps 127.0.0.1:8080
bash scripts/env_smoke.sh               # Docker lifecycle smoke (needs Docker daemon)
bash scripts/onboarding_measure.sh      # writes timing JSON; needs Docker
bash scripts/demo.sh                    # builds example demo into ignored demo/; needs Docker
```

- Docker is optional for coding (host Rust works), but required for `env.sh`/`env_smoke.sh`/`onboarding_measure.sh`/`demo.sh`. In this workspace, the current session may need `newgrp docker -c '...'` until the user re-logs into the desktop.
- Docker Hub is unreachable here. Base images `rust:1.85-bookworm` and `debian:bookworm-slim` are preloaded locally; if missing, pull from `docker.m.daocloud.io/library/<image>` then `docker tag` locally.
- Container cache volumes are `cargo-registry`, `cargo-git`, `cargo-target`; `env.sh clean` removes images/containers only, `purge` removes volumes. `MARKBLOG_WORKSPACE` selects the mounted site dir; wrapper only forwards `MARKBLOG_*` env vars.
- Docker dev/runtime stages run as UID/GID 1000 (`markblog`); old root-owned cache volumes from pre-v0.7 images need a one-time `scripts/env.sh purge` to fix `/workspace/target` permission errors.

## Hard invariants (tests/CI lock these)

- Digest compatibility fixture: `tests/fixtures/v010-site/` (snapshot of old posts/blog.toml/templates/static/i18n) MUST keep digest `d06d4ef239722d21bcd99c931e82f8cc8f76a34025e6cd00f129b218397294c2` under `--base-url https://example.com`; `tests/cli.rs::setup()` builds from this fixture. Real `posts/` are blog content and may change freely; don't use root `blog.toml`/`templates/`/`static/`/`i18n/`/`themes/` for experiments (tests copy fixtures into temp sandboxes).
- Pure CLI only: no `/api/`, `control/`, `ui-overrides.json`, task queue, web UI, node/npm/CDN, tokio, DB. `scripts/check_cli_surface.py` fails on residue (`G-CLI-SURFACE`).
- Keep 3 crates only (`pulldown-cmark`, `serde`, `toml`). Preview `serve` writes `preview/` (drafts, local URL) and never touches `dist/`; never publish `preview/`.
- Exit codes: `0` ok, `1` runtime/adapter, `2` input/config error, `3` precondition/verify/contract, `4` unregistered publish target. Every `main.rs` command with flags calls `check_flags(...)`; add new flags to both parsing and whitelist.
- Adding/renaming a gate needs **A16 four-way sync**: `# GATE: <id>` in BOTH `scripts/ci.sh` and `.github/workflows/ci.yml`, entry in `scripts/gates.json` (test fn names must exist in `src/tests.rs` or `tests/cli.rs`; doc anchor must appear in `docs/PROJECT_PLAN.md`), `ci.sh` `[x/N]` numbering consistent, and `scripts/check_gates.py` passing. `src/tests.rs` embeds CI scripts/docs with `include_str!`.
- Docs gate (`scripts/check_docs.py`): required docs (incl. `docs/user/PUBLISH.md`) must exist; README must document every CLI command in `usage()`; README + `docs/user/*.md` must not contain stale control-plane terms (`8090`, `ui-overrides.json`, `markblog api`, etc.); relative links must resolve. Any new CLI command needs README/user-doc updates and `docs_entries_embed_required_docs` in `src/tests.rs`.
- `init` scaffold is compile-time embedded in `src/scaffold.rs`; `scaffold_embedded_assets_match_repo` checks every file under `templates/`, `static/`, `i18n/`, `themes/compact`, `themes/paper` is embedded and byte-identical. Add new theme/template files to `FILES`.
- Config layers are only `default → blog.toml → CLI --base-url`. `config set` does line-preserving atomic update of `blog.toml` (keeps comments), validates via schema/`Config::validate`, and must leave file unchanged on error. Content/config writes use staging → backup → rename → rollback.
- Publish order: registry discovery → target resolution → base_url effective value (`--base-url` > manifest > blog.toml) → strict verify → dry-run/adapter. Never call an adapter before verify passes. Credentials only via env `MARKBLOG_PUBLISH_<TARGET>_TOKEN`; preflight returns only missing variable names, never values. `publish-targets.toml` is gitignored.
- Emacs integration is one file, Emacs 28+, built-ins only (`editors/emacs/markblog.el`); tests in `editors/emacs/test/markblog-test.el` run under `emacs -Q`. No MELPA/external packages.

## Layout notes

- `src/main.rs` CLI dispatch + `usage()` (source of truth for command surface); `src/config.rs` schema & config command helpers; `src/content.rs` post file ops; `src/publish.rs`/`target.rs` publish + E7 registry; `src/assets.rs` image/static upload management; `src/scaffold.rs` init embedding; `src/build.rs`/`verify.rs`/`util.rs` build kernel & SHA-256/digest; `src/tests.rs` unit + meta/gate tests; `tests/cli.rs` real-binary sandbox tests.
- Runtime artifacts are gitignored: `dist*/`, `preview*/`, `demo/`, `publish*/`, `.markblog-cache-*.json`, `build-report.json`, `verify-report.json`; never commit them or hand-edit generated output.
- Releases: commit style `<type>: <imperative>`; `Cargo.toml` version is the single source of truth, `CHANGELOG.md` must have matching `## [x.y.z]` section, tag is annotated `v<version>`. `v0.7.0` tag already exists; bump version before next tag. Release script does not commit, push, or deploy.
- Theme/assets: optional `templates/home.html` falls back to `index.html` (legacy digest fixture still uses fixture templates); site vars include `post_count`/`tag_count`/`year_count`/`latest_year`/`asset_version`; CSS/JS links use `?v={{asset_version}}`. Built-in themes: default/compact/paper/console; repo `blog.toml` uses `theme = "console"`.
- GitHub Pages deploy: `.github/workflows/pages.yml` builds with auto-computed project-page `base_url` and deploys `dist/` via Pages artifact; Markdown root-relative links in posts are rewritten with `base_path` at build time.
- Bilingual posts pair by filename suffix `*-zh.md` / `*-en.md`: article page gets a top-right language switch; default `language` (zh-CN -> zh) variant is listed/archived/indexed/RSS, other variant page still generated and in sitemap. `tests/cli.rs::setup()` uses the v0.1.0 fixture templates (no switch markup), so switch tests explicitly copy current repo templates.
- `toc = "off"|"on"` (default off preserves digest fixture): when on, build injects heading ids (`sec-*`) + `<aside class="toc">`, and `static/toc.js` handles scrollspy; `static/theme.js` drives console day/night 3-state (auto 06-18 local / light / dark) stored in `localStorage` key `markblog-theme`. Both JS files are embedded in `src/scaffold.rs`.
- Fonts: console theme self-hosts Syne (SIL OFL, Latin variable woff2 at `static/fonts/syne-latin-variable.woff2` + `OFL-Syne.txt`) via `@font-face` 600–800 with Latin `unicode-range`; CJK stays system font; `src/scaffold.rs::BINARY_FILES` embeds the woff2 with `include_bytes!`.
- Icons/brand: `static/icons.svg` sprite (`<use href=".../icons.svg#i-...">`) + `static/favicon.svg`; base templates reference favicon + sprite icons; `check_cli_surface.py` strips SVG xmlns URLs. Console home uses `home.html` with hero/terminal/feature cards and expects site vars (`post_count` etc.).
- Code blocks: `static/code.js` (embedded in scaffold) does client-side token highlighting via safe DOM/text nodes (no innerHTML, no CDN) and adds copy buttons for `.markdown-body pre`; token colors are CSS vars per theme.
- Large-site options (`tag_page_size`, `archive_layout`, `search_excerpt_chars`) default to legacy values (`0`/`single`/`600`) so the fixture digest stays unchanged; repo `blog.toml` and `src/scaffold.rs` enable recommended values (`10`/`year`/`200`).
- P0 (`v0.6.0`) and P1-A/P1-B (`v0.7.0`: assets CLI, Emacs assets-add, publish recipes GitHub Pages/Netlify/S3, full-chain CLI test) are done; `v0.7.0` is tagged. Remaining work is P2 in `docs/ITERATION_PLAN.md` (E3–E6/E8 extension contracts — demand-driven, not scheduled).
