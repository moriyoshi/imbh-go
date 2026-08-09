# Journal

Append-only log of findings, insights, and peer code-review history. Newest entries at the bottom. Do not edit existing entries; append new ones. The `good-sleep` skill consolidates entries into `.agents/docs/LTM/`; `reconcile-journal-ltm` is the only workflow allowed to remove already-consolidated entries.

New work goes below this line as a fresh dated entry. Everything through the 2026-07-24 session has been
consolidated into `.agents/docs/LTM/` and removed from this file — see the canonical record at the bottom.

---

## LTM Consolidation Record

The journal has been **audited against `.agents/docs/LTM/`** (`reconcile-journal-ltm`, 2026-07-25):
every substantive entry from the initial build arc (feasibility → M0–M4 → typed queries → LGTM →
externalization) had its durable knowledge verified present in the LTM documents below, its open
follow-ups moved to `.agents/docs/TODO.md`, and the original entries then removed (LTM is the durable
form). This is the single canonical consolidation record; older per-pass records were merged into it.

### Journal section → LTM document

| Consolidated journal section | LTM document(s) |
|------------------------------|-----------------|
| Agent harness adopted | build-toolchain-and-deps |
| Session summary: feasibility → design → upstream reviews → M0 | zero-copy-arrow-handoff, streaming-query-errors-cancellation, build-toolchain-and-deps |
| Canonical ARCHITECTURE.md added | build-toolchain-and-deps |
| M2 ingest delivered (the full loop) | ingest-and-backpressure |
| M3 errors & cancellation delivered | streaming-query-errors-cancellation |
| M4 hardening: the leak gate | leak-uaf-verification |
| M4 hardening: Valgrind buffer-leak gate | leak-uaf-verification |
| M4: ingest backpressure | ingest-and-backpressure |
| M1 typed queries (scoped, native/JSON encoding) | single-transport-typed-queries |
| Finding: "typed-struct results" mostly reframe as Arrow | single-transport-typed-queries |
| Go-side Arrow→struct decoder (+ a real zero-copy footgun) | arrow-buffer-lifetime-rules, single-transport-typed-queries |
| M1 typed queries complete (span-metrics + Matrix/RED decoders) | single-transport-typed-queries |
| Capstone: implementation phase complete | zero-copy-arrow-handoff, arrow-buffer-lifetime-rules, single-transport-typed-queries |
| User-facing docs, example, license (packaging polish) | build-toolchain-and-deps |
| LGTM query languages (PromQL / LogQL / TraceQL) → Arrow | lgtm-query-languages |
| Capstone II: full binding (SQL + typed + LGTM) | single-transport-typed-queries, lgtm-query-languages |
| Upstream IMBH drift: 3 breaking changes fixed, traces().get_batches | imbh-upstream-surface, ingest-and-backpressure |
| Diffed against imbh-tui: LogQL selectors closed; raw metric points | lgtm-query-languages, single-transport-typed-queries |
| README feature-coverage matrix (+ doc drift fixes) | imbh-upstream-surface |
| tackle-todos sweep: LogQuery builder + Trace tree assembly | imbh-upstream-surface, single-transport-typed-queries |
| tackle-todos sweep (cont'd): discovery/catalog surface + clippy repair | imbh-upstream-surface |
| tackle-todos sweep (final round): traces().search + robustness + sable bug | imbh-upstream-surface, sable-ffi-integration |
| Sweep close-out (2026-07-24) | imbh-upstream-surface |
| sweep addendum: metrics().instant + TraceQuery predicate parity | imbh-upstream-surface |
| adopt imbh-lgtm's Arrow-native execute path | lgtm-query-languages |
| Admin/lifecycle surface + LogPage cursor paging | imbh-upstream-surface, streaming-query-errors-cancellation |
| imbh migrated to crates.io 0.1.0 | build-toolchain-and-deps |
| sable pinned as a git dep | build-toolchain-and-deps |
| Session capstone: remaining-TODO sweep + externalization + doc sync | build-toolchain-and-deps, streaming-query-errors-cancellation, imbh-upstream-surface |
| Context-only query API + OP_LOG_COUNT | single-transport-typed-queries, sable-ffi-integration |
| Finding: sable.CallCtx genuinely aborts the Rust-side future | sable-ffi-integration |

### LTM documents (all standalone; no synthesis/merge layer yet)

| Document | Captures |
|----------|----------|
| zero-copy-arrow-handoff | Arrow C Data Interface handoff + the two-free ownership protocol |
| arrow-buffer-lifetime-rules | Move-on-import, `String.Value` aliasing, the `strings.Clone` rule |
| leak-uaf-verification | The `LIVE_BATCHES` counter gate + the Valgrind buffer gate |
| streaming-query-errors-cancellation | Per-batch cursor, out-of-band error channel, `NextCtx`, the scalar side-channel pattern |
| ingest-and-backpressure | OTLP byte-`Call` ingest + the global admission cap |
| single-transport-typed-queries | Arrow-everywhere architecture, native-JSON typed queries, Go-side decoders |
| lgtm-query-languages | PromQL/LogQL/TraceQL wiring, `execute_*_batches`, language semantics |
| imbh-upstream-surface | IMBH constraints, drift, column types, admin/ops surface + op-id map, working practices |
| build-toolchain-and-deps | Combined staticlib build model, toolchain pin, cgo constraints, dependency sourcing |
| sable-ffi-integration | sable API shapes, real cancellation, the empty-result `0x1` memory-safety bug + fix |

Open follow-ups extracted to `.agents/docs/TODO.md` ("Watch-items / deferred"). Full index:
`.agents/docs/LTM/INDEX.md`.

---

## Deep Sleep Consolidation Record

`deep-sleep` (2026-07-25) — second-stage consolidation. The 10 topic-level LTM documents were grouped
into 3 synthesis documents for faster orientation; **all source documents were kept intact** for
traceability (no deletions, no overwrites).

| Synthesis document | Consolidates |
|--------------------|--------------|
| ffi-ownership-and-safety-synthesis | zero-copy-arrow-handoff, arrow-buffer-lifetime-rules, leak-uaf-verification |
| data-path-synthesis | ingest-and-backpressure, streaming-query-errors-cancellation, single-transport-typed-queries, lgtm-query-languages |
| upstream-integration-synthesis | build-toolchain-and-deps, imbh-upstream-surface, sable-ffi-integration |

Every source document feeds a synthesis; none were left standalone. `.agents/docs/LTM/INDEX.md` now
separates synthesis documents from source documents. See it for the full index.

---

## Prebuilt libimbhgo.a distribution (2026-07-25)

Added a distribution path so consumers can build the binding **without a Rust toolchain**: per-platform
prebuilt `libimbhgo.a` archives on GitHub Releases plus a Go fetch tool.

**Why the previous model blocked consumers.** The cgo link line lived in `db.go` as
`-L${SRCDIR}/rust/target/release -limbhgo`. For a downstream `go get` user `${SRCDIR}` is the
read-only module cache with no archive, so the package could not link without cloning and building
the Rust side. The sanctioned override (per sable's link_extern.go) is `CGO_LDFLAGS="-L<dir>
-limbhgo"`; the header ships with the source so `-I${SRCDIR}` keeps working.

**What landed.**
- `link_linux.go` / `link_darwin.go` / `link_windows.go`: GOOS-gated `#cgo LDFLAGS`, moved out of
  `db.go` (which keeps only `CFLAGS: -I${SRCDIR}` + the Arrow-struct preamble). The `-L${SRCDIR}/
  rust/target/release` search dir stays as the local-dev default; for a consumer that dir is absent
  in the module cache, so the linker resolves `-limbhgo` from the `CGO_LDFLAGS` dir instead. System
  libs are now per-OS (Linux keeps `-lpthread -lm -ldl`; darwin/windows differ).
- `internal/release`: cgo-free single source of truth for `Version`, the asset naming/URL scheme,
  and glibc-vs-musl detection. `version.go` re-exports `imbhgo.Version` from it. Keeping this cgo-free
  is load-bearing: the fetch tool must build before the archive it fetches exists.
- `cmd/imbhgo-fetch`: pure-Go tool — resolves the cell (GOOS/GOARCH + libc), downloads the
  `.a.zst` asset, verifies SHA-256 against the release `SHA256SUMS`, zstd-decompresses into a cached
  `libimbhgo.a`, and prints `CGO_LDFLAGS`. Idempotent (checksum sidecar), `-force`, `-print-env`,
  `-base-url` (mirror/test) overrides. httptest-based unit tests, no network.
- `scripts/build-release.sh` + `.github/workflows/release.yml`: cross-build the 7-cell matrix
  (Linux amd64/arm64 glibc+musl via zig cc, macOS amd64/arm64 native, Windows amd64 best-effort),
  strip, `zstd -19`, publish assets + `SHA256SUMS`, then a **no-Rust smoke job** that fetches and
  builds a consumer with only Go installed.

**Verified locally (arm64).** Synthesized an asset from the existing archive, served it over HTTP,
ran the real fetch tool (download → checksum → decompress → correct `CGO_LDFLAGS`), then built and ran
`examples/quickstart` from a source copy with **no `rust/target`** — linking solely via the fetched
cache archive. It executed real IMBH queries, proving the end-to-end no-Rust path. `zstd -3` already
shrinks the archive 491 MB → 81 MB (release uses `-19`).

**Constraints to remember.** The whole assembly is pinned to Go `1.26.4` (`//go:linkname`); `go.mod`
enforces it, so archives key to the module release, not a separate Go-version axis. Prebuilt matrix is
arch x OS x libc. `Version` in `internal/release/release.go` must match the release tag (CI checks
this). darwin/windows system-lib sets in the `link_*.go` files are first-pass and to be confirmed on
real runners; sable's link_extern.go emits Linux-only libs unconditionally, so non-Linux cells may
need an upstream sable GOOS-gate + re-pin.

**Findings & verification details (2026-07-25, follow-on to the entry above).**

- *The read-only module cache is the crux, not the archive format.* A prebuilt `.a` is trivial to
  produce; the real blocker was that `-L${SRCDIR}/...` resolves to the immutable module cache for a
  `go get` consumer. The fix is not to write into `${SRCDIR}` but to let `CGO_LDFLAGS` (searched by
  the linker regardless of order) point at a user-writable cache dir — a nonexistent `${SRCDIR}` `-L`
  dir is silently ignored, so the same link line works for both local dev and prebuilt consumers.
- *Chicken-and-egg avoided by an internal cgo-free package.* `cmd/imbhgo-fetch` must build with only
  Go and no archive. Putting `Version` + asset naming in `internal/release` (no `import "C"`) and
  re-exporting `imbhgo.Version` from it keeps the fetcher independent of the very library it fetches.
  Importing the top-level `imbhgo` package from the tool would have reintroduced the cgo/archive dep.
- *`strip` barely shrinks a static archive; compression is the real lever.* `strip -S` on the 468 MiB
  combined `.a` did not reduce size (static archives are relocatable-object bundles). `zstd -3` alone
  took it 491 MB → 81 MB in <1 s; `-19` (release) is smaller still. So the distribution win comes from
  compression + GitHub Releases, which is also why `go:embed` is unusable here (too big for the module).
- *Decisive no-Rust proof method.* rsync the repo minus `rust/target` into a copy, then build+run
  `examples/quickstart` from it with the archive supplied only via `CGO_LDFLAGS` pointing at the
  fetch-tool cache. Because the copy has no `rust/target/release/libimbhgo.a`, a successful link+run
  can *only* have resolved `-limbhgo` from the fetched archive. It ran real SQL/LogQL/metric queries.
- *Build-graph facts.* `go mod tidy` promoted `github.com/klauspost/compress` from indirect to a
  direct require (used by the fetcher for zstd); `go.sum` needed no change (already transitively
  present). `proto-cdata/` is a *separate module* (own `go.mod`, own `libprotobatch.a`) so it is
  excluded from `./...` and untouched by the link-file refactor. Gate green: gofmt/build/vet clean,
  `go test -tags sable_extern_lib -race ./...` passes incl. the leak/UAF gates after the link change.
- *CI guardrail.* `release.yml` fails fast if the pushed tag != `internal/release.Version`, preventing
  an asset set whose names disagree with the version compiled into the binding.

**CD fix: pin Zig version in release.yml (2026-07-25).**

- *Symptom.* The Release workflow (run 30112128162) failed at the `Install zig (cross C compiler)`
  step with `Unexpected HTTP response: 404`; the post-step then reported `Unable to locate executable
  file: zig`. No Go/Rust build ever ran — the failure is upstream of compilation.
- *Root cause — not a toolchain mismatch.* The Go pin is correct and consistent (`go.mod` `toolchain
  go1.26.4` == `release.yml` `GO_VERSION: 1.26.4`). The break was `mlugg/setup-zig` with no `version:`
  input: an unpinned resolve tracks the *latest* Zig, and Zig's download index prunes/moves older
  tarballs, so the download starts 404-ing with no change on our side. It's a dependency/infra break,
  not a code or toolchain problem.
- *Fix.* Added `with: version: 0.14.1` to the `Install zig` step in `.github/workflows/release.yml`
  (action SHA pin unchanged: `mlugg/setup-zig@53fc45b # v1.2.2`). Pinning makes the cross-C compiler
  (`zig cc` for the Linux glibc/musl + Windows-gnu cells) reproducible.
- *Scope / verification.* Workflow-only change; the local cargo/go gate does not cover
  `.github/workflows/`, so it is exercised only when Release runs on a `v*` tag push. Not yet
  validated on a real runner — re-run the failed workflow or re-tag to confirm.
- *Follow-ups if it recurs.* `mlugg/setup-zig` also accepts a `mirror:` input if the default mirror
  is the one 404-ing; a newer setup-zig release hardened mirror-fallback (re-pin the SHA if bumped).
  If `0.14.1` proves wrong for any target's `zig cc` behavior, swap to the validated version.

**CD fix round 2: setup-zig v2, retired macos-13 runner, macOS-hostile build script (2026-07-25).**

- *Symptom.* Release run 30117003086 (tag `v0.1.0`) failed in every build cell. Three independent
  causes, not one — the previous entry's Zig version pin was necessary but not sufficient.
- *Cause 1 — setup-zig v1.x cannot download Zig 0.14.1 at all.* All 5 zig-using cells (4 Linux + the
  best-effort Windows cell) died at `Install zig` with every mirror returning 404, then
  `Unable to locate executable file: zig`. v1.2.2 unconditionally builds the tarball name in the
  pre-rename `zig-<os>-<arch>-<ver>` order, but Zig flipped it to `zig-<arch>-<os>-<ver>` starting
  with **0.14.1** — the exact version the last fix pinned. Verified directly: the official
  `.../download/0.14.1/zig-x86_64-linux-0.14.1.tar.xz` returns 200, the `zig-linux-x86_64-…` name
  v1.2.2 requests returns 404. v1 also probed `ziglang.org/builds` (nightlies) as its official
  fallback rather than `ziglang.org/download/<ver>`, so the last-ditch attempt 404s too.
- *Fix 1.* Re-pinned to `mlugg/setup-zig@d1434d08867e3ee9daa34448df10607b98908d29 # v2.2.1`, whose
  `getTarballName()` applies the rename cutoff (`< 0.14.1` -> old order) and whose fallback is
  `download/<ver>`; it also refreshes the mirror list from `download/community-mirrors.txt` at run
  time. Inputs are source-compatible, so `version: 0.14.1` carries over unchanged.
- *Not the cause: the Codeberg move.* Development moved to `codeberg.org/mlugg/setup-zig`, but
  `github.com/mlugg/setup-zig` is a live read-only mirror carrying all tags through v2.2.1, and
  GitHub Actions cannot reference actions hosted off GitHub — so the `mlugg/setup-zig@<sha>` form
  stays correct. The run log confirms the action itself downloaded fine; only Zig's tarball 404'd.
- *Cause 2 — `macos-13` is retired.* The darwin/amd64 job was never assigned a runner (no
  `runner_name`, no logs, queued 4h13m until the run was cancelled). GitHub retired the macOS 13
  image on 2025-12-04. Fixed by moving that cell to `macos-15-intel`, the last x86_64 macOS label
  Actions will offer (available to ~2027-08).
- *Cause 3 — `scripts/build-release.sh` aborted on macOS.* darwin/arm64 failed in 20s with
  `line 54: cargo_env[@]: unbound variable`. macOS ships bash 3.2, where an empty array expands as
  *unset* under `set -u`; only the darwin cells hit it because they alone pass an empty `CROSS_CC`,
  leaving `cargo_env` empty. Fixed with the `${cargo_env[@]+"${cargo_env[@]}"}` guard. A second
  latent macOS break was fixed pre-emptively in the same pass: line 75 called `sha256sum`, which is
  coreutils-only and absent from the macOS runner image, so both darwin cells would have failed at
  the checksum step even after the array fix — now dispatched through a `sha256()` helper that falls
  back to `shasum -a 256` (identical output format).
- *Verification.* `bash -n` clean; the empty-array guard exercised standalone under `set -u`; the
  no-`CROSS_CC` path re-run locally and confirmed to reach `cargo build` (it now fails only on the
  deliberately bogus target triple, not at line 54); workflow YAML re-parsed and the matrix/step pins
  re-read from it. Runner-side behaviour (`macos-15-intel` availability, the v2.2.1 Zig download) is
  still only validated against upstream URLs and GitHub's tag/API data — a real Release run is needed
  to confirm. Re-running requires deleting and re-pushing `v0.1.0`, since the trigger is a tag push.
- *Follow-ups.* (a) The whole release path is still **unvalidated on a real runner** — three separate
  breaks each masked the next, and nothing downstream of `Install zig` (cargo cross-build, strip,
  zstd, upload, `publish`, the no-Rust `smoke` job) has ever executed. Expect further first-run
  failures past this point, particularly the darwin cells and the `link_darwin.go`/`link_windows.go`
  system-lib sets already flagged in `TODO.md`. (b) Zig's tarball-naming cutoff is a *version*-keyed
  rule, so the `version: 0.14.1` pin and the setup-zig major are coupled — re-check both together if
  either moves. (c) `release.yml` still reads `github.event.inputs.version` under an
  `event_name == 'workflow_dispatch'` branch, but the workflow declares only a `push` tag trigger, so
  that branch is dead; adding `workflow_dispatch` would make re-validation far cheaper than the
  delete-and-re-push-the-tag cycle currently required. (d) Both `actions/checkout` and setup-zig now
  emit Node-20 deprecation warnings on the runner; harmless today, a forced-migration risk later.

**CD fix round 3: zig-as-cargo-CC wiring, and sable did not compile on macOS (2026-07-25).**

- *Where round 2 got to.* Release run 30145742724 confirmed all three round-2 fixes: `Install zig`
  went green on all five zig cells, `macos-15-intel` got a runner, and both darwin cells ran the
  real build for the first time. Every cell then failed further downstream — exactly the "nothing
  past `Install zig` has ever executed" risk that entry called out.
- *Cause 4 — `CROSS_CC` is a command line, but cargo/cc-rs want an executable path.* All five
  zig cells died in `Build, strip, compress`. Two distinct symptoms, one root cause:
  `CARGO_TARGET_<TRIPLE>_LINKER=${CROSS_CC%% *}` truncated to bare `zig`, so rustc invoked
  `zig -m64 …` → `error: unknown command: -m64`; and `CC_<target>="zig cc -target …"` made cc-rs
  keep only the first word, invoking `zig -E …` and breaking `zstd-sys` in every cell.
- *Fix 4.* `scripts/build-release.sh` now generates executable **shims** (`mkshim`) and points
  `CC_`/`CXX_`/`AR_` at them. Two details, both found by running it rather than reasoning about it:
  (a) cc-rs *appends its own* `--target=<rust triple>`, and zig triples are arch-os-abi vs Rust's
  arch-vendor-os-abi, so zig rejects it (`unable to parse target query
  'x86_64-unknown-linux-musl': UnknownOperatingSystem`) — the shim strips that flag, since the
  `-target` baked in from `CROSS_CC` is authoritative; (b) the linker override was **deleted
  outright**. `rust/` is `crate-type = ["staticlib"]` with no bins, so cargo never links a target
  artifact (rustc archives the `.a` itself) — the override bought nothing, and on the cell where
  target == host it hijacked *build-script* linking, which is what produced `-m64`. The global
  `export CC` went too: it aimed the cross compiler at host build scripts.
- *Cause 5 — sable does not build for Apple targets.* Both darwin cells failed with 6 × `E0425`
  (`eventfd`, `EFD_NONBLOCK`, `EFD_CLOEXEC` not in `libc`). sable's README claimed the completion
  doorbell was "the one genuinely OS-specific piece" and that macOS needed "no further Rust/Go
  changes beyond certification". Both claims were wrong: `doorbell.rs` *is* abstracted, but
  `goexec.rs` and `lib.rs` each called `libc::eventfd` unconditionally. sable's
  `SABLE_PIPE_DOORBELL=1` mode only exercised the completion doorbell, so Linux never caught it.
- *Fix 5 (upstream, sable `62f3f34`, branch `fix/macos-eventfd-port`).* `goexec.rs` now uses
  `doorbell::Doorbell` for its per-worker doorbells — no Go change needed, because `goexecWorker`
  already reads ≤8 bytes then drains, the contract `doorbell.rs` documents. `rust_awaits_go` stays
  Linux-only *by design*: its eventfd is a **value channel** (Go writes a `u64` Rust reads) shared
  under a single fd, so a pipe/socketpair port means widening `sable_go_compute` to two fds and
  reworking a close protocol the code flags as fd-reuse-race-sensitive — real design work, for
  demo surface no embedder uses. Its two entry points stay **present on every target** because
  `bridge_fast.go` calls them unconditionally (gating the symbols out would break the Go link off
  Linux); off Linux they fall back to a plain compute and still complete their token. sable's
  README/JOURNAL were corrected to match.
- *The verification lesson.* After two rounds of fixing blind, this round was verified locally
  first. Three techniques worth reusing: (1) `cargo check --target {aarch64,x86_64}-apple-darwin`
  needs **no macOS SDK** (check never links), so Apple-target breakage is catchable from Linux —
  it reproduced the exact 6 CI errors in seconds; (2) `zig cc -target aarch64-macos` bundles macOS
  libc headers, and a staticlib needs no linker, so the **whole darwin cell** was reproduced on
  this Linux box — a 330 MB `libimbhgo.a` of 1878 `Mach-O 64-bit arm64` members carrying
  `imbhgo_open` / `sable_goexec_worker_efd` / `sable_spawn_rust_awaits_go`; (3) the full release
  script was run for `x86_64-unknown-linux-musl` (cross) and `aarch64-unknown-linux-gnu`
  (target == host, the `-m64` pathology), both producing real artifacts.
- *Gate.* imbh-go re-pinned to sable `62f3f34` / Go `v0.0.0-20260725060011-62f3f347a505`; cargo
  build + clippy clean, `gofmt`/`go build`/`go vet` clean, `go test -tags sable_extern_lib -race
  ./...` green incl. the leak/UAF gates. Upstream sable: `make test`, `test-safe`, `test-pipe` all
  green under `-race`, and `TestGoExec` passes 3/3 under `SABLE_PIPE_DOORBELL=1` — the macOS
  primitive — which is the direct evidence for the `goexec.rs` swap. Pre-existing and untouched in
  sable: 32 `not_unsafe_ptr_arg_deref` clippy errors (identical count at the parent commit) and
  `cargo fmt` drift in files this change never touched.
- *Still unverified.* No release run has yet gone past `Build, strip, compress` on a real runner:
  `upload-artifact`, `publish`, and the no-Rust `smoke` job remain unexercised, as do the darwin
  cells' **native** clang path (local proof used `zig cc`) and sable on real macOS hardware. The
  `link_darwin.go` / `link_windows.go` system-lib sets in `TODO.md` are the likeliest next snag,
  and they surface in `smoke`, not in `build`.
- *Addendum — sable PR #2, and a stale doc claim corrected.* Opened
  https://github.com/moriyoshi/sable/pull/2 for the macOS port (1 commit, 4 files, `MERGEABLE`). Two
  findings while doing so. (1) **The "545d04f is not on `main`" note was stale**: sable PR #1 merged
  on 2026-07-24 as `bff774f`, so that commit had been an ancestor of `main` all along and the
  matching TODO was already satisfied upstream — the claim had simply been copied forward across
  `TODO.md` / `PLAN.md` / `ARCHITECTURE.md` / LTM without re-checking. `gh api
  repos/<repo>/compare/main...<rev>` settles it in one call. (2) **`required_signatures` is checked
  against the incoming commit, not the merge commit.** PR #2 reports `mergeable_state=blocked`
  because `62f3f34` is unsigned, whereas PR #1 merged because its head `545d04f` was itself signed
  (`verified=true`). GitHub *does* sign merge commits it creates (`bff774f` is `verified=true,
  signer=GitHub`), but that alone does not satisfy the rule — an initial reading that assumed it did
  was wrong. Unblock by signing + force-pushing (interactive; the SSH key is passphrase-protected and
  no agent runs here) or by squash-merging so GitHub authors the landing commit. Both change the SHA,
  so imbh-go must be re-pinned after the merge either way.
- *Addendum 2 — sable PR #2 merged; re-pinned onto `main` (2026-07-26).* Upstream landed the macOS port,
  so the pin moved from the fix-branch commit to **`main` at `30b2c30`** /
  `v0.0.0-20260726022811-30b2c30322c5`. Three things worth recording. (1) **The pinned SHA did not
  survive the merge.** PR #2 was signed and *extended* upstream before landing — the merged head was
  `2212f2f`, "Port the Go build and test suite to run on macOS", which builds on our change — so the
  `62f3f34` this repo pinned ended up an orphan reachable from no branch. `compare/main...62f3f34`
  reported `ahead=1`, which is the tell; the *content* was on `main` (verified by reading `goexec.rs`
  and `lib.rs` at `ref=main`), only the commit identity differed. General rule: never treat a branch
  head you pushed as a durable pin — re-pin to the post-merge `main` SHA and re-run the gate.
  (2) **`main` had moved 12 commits ahead**, adding upstream CI/emulation harnesses, native Windows CI,
  and a Windows portable port — so this was not a no-op re-pin and the whole gate was re-run: cargo
  build + clippy clean, `gofmt`/`go build`/`go vet` clean, `go test -tags sable_extern_lib -race`
  green incl. the leak/UAF gates, plus a full `aarch64-apple-darwin` staticlib cross-built again with
  `zig cc` (Mach-O arm64 confirmed). (3) **Upstream GOOS-gated `link_extern.go`** — it now emits
  `#cgo linux`/`darwin`/`windows` sets instead of the Linux libs unconditionally, which closes the
  sable half of the darwin/windows link-libs TODO. Our own `link_darwin.go`/`link_windows.go` are
  still unverified first-pass guesses, and they must *union* correctly with sable's (sable adds
  `-liconv` on darwin and `-ldbghelp` on windows that ours do not list). Those surface in `smoke`.
- *Doc-hygiene note.* Two TODO items turned out to be **already satisfied upstream but never
  re-checked**, and the stale wording had been copied forward across `TODO.md` / `PLAN.md` /
  `ARCHITECTURE.md` / `OVERVIEW.md` / LTM — including, briefly, into this session's own edits before
  it was caught. `545d04f` had been on `main` since PR #1 merged on 2026-07-24. One `gh api
  repos/<repo>/compare/main...<rev>` call settles such a claim; prefer that over trusting the prose.

**CD round 4: the release actually shipped (2026-07-26).**

- *Outcome.* Run 30185313898 concluded **`success`**. All six real cells built, `publish` attached six
  `.a.zst` assets + per-asset `.sha256` + a combined `SHA256SUMS` to `v0.1.0`, and both `smoke` jobs
  passed. That closes the standing "nothing downstream of `Install zig` has ever executed" gap: the
  cargo build, strip, zstd, upload, publish, and the no-Rust consumer path are all now exercised.
- *The macOS port holds on real hardware.* Both darwin cells build with the runners' **native clang**,
  not just the local `zig cc` reproduction — so the sable eventfd port (upstream PR #2) is confirmed
  end-to-end, not merely "compiles under a cross toolchain".
- *`continue-on-error` semantics, settled empirically.* The docs pages for `jobs.<id>.continue-on-error`
  and `needs` do not state how they interact, so this run is the evidence: `windows/amd64` failed, yet
  `publish` (which declares `needs: build`) **ran**, and the overall run conclusion was `success`. A
  failed best-effort matrix leg neither fails the run nor blocks dependents.
- *Windows cannot pass as configured — not a regression.* It dies compiling sable with **default
  features**: `std::os::unix::io::RawFd` in `reactor.rs`/`lib.rs`, plus `libc::read`'s size arg being
  `u32` on Windows vs `usize`. Upstream is explicit that Windows runs the **portable fallback** only
  (`--no-default-features` + Go `-tags sable_portable`), with the fast path pending an IOCP doorbell.
  Wiring that up here is a feature (a cargo feature to drop sable's defaults for that cell, plus a Go
  build combining `sable_portable` with `sable_extern_lib`), not a CI fix. Decision deferred to TODO.
- *The `smoke` failure was a Go-checksum-DB race, not our code.* Both smoke jobs failed with
  `sum.golang.org/lookup/...@v0.1.0: 500 Internal Server Error`. `sum.golang.org` only learns of a
  version when someone asks for it; the first lookup makes it fetch from `proxy.golang.org`, and until
  that lands it answers 500. The timing is unambiguous: the proxy recorded `v0.1.0` at **02:54:25Z**
  and the job asked at **~02:55:5xZ**. Confirmed two ways — the full consumer path reproduced locally
  (`go get` → `imbhgo-fetch` → build with `-tags sable_extern_lib` → ran, no Rust toolchain), and a
  plain re-run of the unchanged jobs went green. **Every first release of a new tag will race this**,
  so `release.yml` now retries both module fetches with backoff. Deliberately *not* `GONOSUMDB` /
  `-insecure`: that would "fix" it by skipping the very verification this job exists to prove.
- *Self-caught bug in that fix.* The first draft wrote `retry go run ... -print-env >fetch-env.sh`.
  The redirection binds to the `retry` call, so the file is opened (and truncated) once and every
  attempt appends — a partial failed attempt would concatenate with the successful one into an invalid
  env script that `eval` would then run. Redirection now lives inside the retried function, so each
  attempt truncates.
- *Still open.* No **test** CI exists — `go test -race` and the Rust suite have still only ever run on
  the local arm64 box; `release.yml` builds and publishes but never tests. And `link_darwin.go` /
  `link_windows.go` remain unverified for their own platforms: `smoke` only covers linux/{amd64,arm64},
  so the darwin link sets were never exercised by a real link even though the darwin *archives* ship.

**CD round 5: Windows unblocked upstream; re-pinned to sable `0c6fe56` (2026-07-26).**

- *What landed upstream.* sable merged the Windows fast crossing (its PR #7) and **IOCP fd-fusion**
  (#10, "Go owns the overlapped read, Rust awaits the count"), plus a `win_reactor` module gated
  `#[cfg(all(feature = "fast", windows))]` mirroring the Unix `reactor`. The previously-fatal
  `use std::os::unix::io::RawFd` lines in `reactor.rs`/`lib.rs` are now behind `cfg(unix)`. Upstream CI
  builds the **fast** staticlib for `x86_64-pc-windows-gnu` natively — the exact triple this cell uses.
- *Re-pinned* to `main` at `0c6fe56` / `v0.0.0-20260726045720-0c6fe56eb099`. Full Linux gate green
  (cargo build + clippy, gofmt/build/vet, `go test -race` incl. the leak/UAF gates).
- *The windows cell now builds.* Reproduced locally through the real release script: a 340 MB
  `libimbhgo.a` of **2732 `Intel amd64 COFF` members** exporting `imbhgo_open`, `imbhgo_shell_free`,
  `sable_goexec_init`, `sable_call_result`, then stripped/compressed/checksummed to a 46 MB asset.
- *Two local-only tooling notes.* (1) The first attempt died on `error calling dlltool
  'x86_64-w64-mingw32-dlltool': No such file or directory` — a **host** gap, not a code problem: rustc
  needs dlltool for windows-gnu import libraries. CI already installs `binutils-mingw-w64-x86-64` (for
  `strip`), which provides it; locally a `printf '#!/bin/sh\nexec zig dlltool "$@"\n'` shim sufficed,
  since zig ships an llvm-dlltool drop-in. Deliberately **not** added to the shipped script — CI has the
  real binutils. (2) Re-pinning hit the *same* `sum.golang.org` 500 diagnosed in round 4, on a
  minutes-old commit — independent confirmation that the retry added to `release.yml` addresses a real,
  recurring race rather than a one-off.
- *Kept `best_effort: true`, and why.* The flag gates only **failure**; a green build still uploads and
  publishes, so keeping it costs nothing but regression detection. What is still unverified is *this
  binding* on Windows, not sable: nothing link-tests or runs the archive, because `smoke` covers only
  linux/{amd64,arm64}, and `link_windows.go`'s set is a first-pass guess that must union with sable's
  (sable contributes `-lkernel32` and `-ldbghelp` that ours omits). The workflow comment was rewritten
  to state that current reason instead of the stale "unverified sable support". Promote the cell to
  blocking once a windows smoke job exists.

## 2026-07-28 — `imbhgo-fetch -print-env` picked its shell from the wrong axis (downstream windows CI break)

A consumer (`moriyoshi/cornus`, [run 30339923183](https://github.com/moriyoshi/cornus/actions/runs/30339923183/job/90214109442))
failed its `windows/amd64` release leg. The interesting part is *where*: not at the link step everyone
expected (see the standing windows TODO), but three lines earlier, in our own fetch tool.

- *The failure.* The consumer does exactly what our README documents —
  `eval "$(go run …/cmd/imbhgo-fetch@v0.1.0 -print-env)"` — then asserts `CGO_LDFLAGS` is non-empty.
  The download itself was **entirely successful** (`installed C:\Users\runneradmin\AppData\Local\imbhgo\v0.1.0\windows-amd64\libimbhgo.a`),
  and the very next line was `ERROR: imbhgo-fetch did not report CGO_LDFLAGS`.
- *Root cause.* `emit` branched on `o.goos == "windows"` and printed cmd.exe syntax, `set CGO_LDFLAGS=…`.
  The consumer's shell is git-bash (what the GitHub Actions `bash` shell is on a windows runner), where
  `set VAR=…` is the POSIX builtin that assigns **positional parameters** — it succeeds, exports nothing,
  and returns 0. A silent no-op, which is why the failure surfaced as an empty variable rather than an
  eval error.
- *The category of bug.* The dialect was derived from the wrong axis. **The target GOOS says nothing
  about the shell the tool was invoked from** — they are independent, and doubly so when cross-compiling
  (`-os windows` from Linux hit the same branch). The only thing that knows the dialect is the caller,
  so it became a flag: `-shell sh|cmd|powershell`, POSIX default, validated in `run` before any download.
- *Quoting hardened while there.* `%q` (Go quoting, inside double quotes) happened to survive bash for
  `C:\…` paths, but not a `$`. Now single-quote escaping per dialect (`'\''` for POSIX, doubling for
  PowerShell). Separately, `cmd/go`'s `CGO_LDFLAGS` splitter only honours a quote that **opens a whole
  field**, so a cache dir containing a space needs `'-LC:\Program Files\…'`, not `-L'C:\Program Files\…'`
  — routine under a Windows user profile, and previously broken. `ldflagsFor` handles it.
- *Regression gates.* `TestFetchPrintEnvIsPOSIXForWindowsTarget` (target windows must still print
  `export`), `TestEnvLineDialects`, `TestEnvLineQuotesEmbeddedQuote`, `TestLdflagsForQuotesWholeSearchPath`,
  `TestRunRejectsUnknownShell`. Full Go gate green under `-race`; no Rust change.
- *The real lesson, and the cost.* This is the second-order cost of `best_effort: true` on a cell with no
  smoke job: we publish a windows archive that no CI ever *consumes*, so the first consumer is the test.
  A windows smoke job running the documented `eval` line under the Actions `bash` shell would have caught
  this in one step, and would still catch the link-time failure the TODO predicts. Note also that the fix
  reaches nobody until a **`v0.1.1`** tag exists — consumers pin `imbhgo-fetch@v0.1.0`, and a module-proxy
  pin is immune to fixes on `main`.

## 2026-07-28 — CI at last: `ci.yml` runs the standard gate on both Linux arches (+ an Apple compile guard)

Until today the repo had CD but no CI: `release.yml` builds six cells and publishes them on a tag, but it
never runs a test, so `go test -race ./...` and clippy had only ever run on one arm64 developer box. Added
`.github/workflows/ci.yml` (push to `main`, every PR, `workflow_dispatch`; `concurrency` cancels superseded
PR runs but never a `main` run).

- *Shape.* Three jobs. `lint` needs neither Rust nor the 450 MB archive — `gofmt -l`, `go vet` + `go test
  -race` over the deliberately cgo-free `./cmd/...` and `./internal/...`, and a `CGO_ENABLED=0`
  cross-compile of `imbhgo-fetch` for all five published cells — so a formatting or pure-Go break reports
  in about a minute instead of after a DataFusion build. `gate` is the real thing on `linux/amd64`
  (`ubuntu-latest`) and `linux/arm64` (`ubuntu-24.04-arm`): `cargo build --release` (host build, no
  `--target`, so the archive lands where `link_linux.go`'s `-L${SRCDIR}/rust/target/release` already looks
  and cgo needs no `CGO_LDFLAGS`) → `go build` → `go vet` → `go test -race` → `go run ./examples/quickstart`
  → `cargo clippy -- -D warnings`. `apple-check` is compile-only for the two Apple triples.
- *`if: ${{ !cancelled() }}` from `go vet` onward.* One failing check must not hide the others; a single run
  should report vet + tests + clippy together rather than one per push. Clippy is deliberately **last**: it
  reaches the workspace crate through `RUSTC_WORKSPACE_WRAPPER`, so only `rust/src/lib.rs` recompiles once
  the release build above is warm, and its `-D warnings` failure never costs us the test signal.
- *No `cargo test`, deliberately.* `rust/` carries no `#[test]` and its only target is a `staticlib` whose
  sable half resolves Go runtime symbols; a test harness would have nothing to assert and nothing to link
  against. The Rust code is covered through the Go suite.
- *No `cargo fmt --check`, and this is a real finding.* `rust/src/lib.rs` is **not** rustfmt-clean at the
  default `max_width = 100` — it is written at roughly 110 and rustfmt wants to break `split_json_req`,
  the `sable::register(OP_*, …)` block, the `let`-chains, and more. Adding the check would have made CI red
  on day one. Landing it later means either accepting a large reformat diff or committing a `rustfmt.toml`
  with the wider width; either is a deliberate decision, not a drive-by.
- *The Apple guard runs on macOS, and the old TODO's premise was wrong.* The standing item claimed `cargo
  check --target {aarch64,x86_64}-apple-darwin` "needs no macOS SDK (check never links), so a plain Linux
  job works". Check never links, but it **does run build scripts** — and those compile C. Measured on this
  Linux box: `cargo check --release --target x86_64-apple-darwin` dies in cc-rs building `zstd-sys` with
  `cc: error: unrecognized command-line option '-arch'` (cc-rs hands the host gcc `-arch x86_64
  -mmacosx-version-min=10.7`). Making it work on Linux would need the same zig-cc shims
  `scripts/build-release.sh` carries. A `macos-14` runner compiles both triples natively with Xcode's clang
  and no cross setup — and the repo is public, so the runner is free. Note the aarch64 case would have
  hidden this: `rust/target/aarch64-apple-darwin/` already existed locally with cached build-script output,
  so only the untouched x86_64 triple exposed the failure. Pick the cold cell when validating a cross build.
- *Caching.* `Swatinem/rust-cache` with `workspaces: rust` and `save-if: github.ref == 'refs/heads/main'`,
  so PR branches restore main's warm entry but can never evict it (repo-wide cache is 10 GB and this tree
  is large: the host `rust/target/release` here is 6.8 GB, each `--target` cell about 1.6 GB).
- *Local dry-run before landing.* Every step was executed on this box first: `gofmt -l .` clean, `go vet`
  clean, the cgo-free tests pass, all five cross-compiles of `imbhgo-fetch` build, `go test -race -count=1
  ./...` green in 8.6 s wall (the Rust build, not the suite, is what makes CI slow), the quickstart prints
  its three sections, and `cargo clippy --release -- -D warnings` is clean.
- *Still open.* The first real-runner run is the validation bar (same one `release.yml` had to clear) —
  watch runner disk and cold-build wall clock (`timeout-minutes: 120`). And `windows/amd64` is still
  build-only and best-effort: the smoke job the previous entry argued for is not part of this change.

## 2026-07-28 — a native `windows/amd64` gate (the cell we published but never linked)

Follow-up to the CI entry above. `windows/amd64` was the one published cell with no verification of any
kind: `release.yml` cross-builds it with zig, `best_effort: true` gates only *failure*, so a green build
uploads and publishes an archive that nothing has ever linked or run. Added `gate-windows` to `ci.yml`.

- *Recipe, borrowed rather than invented.* sable's own `verify-windows` job certifies this exact triple
  natively, so this follows it: `windows-latest`, `defaults.run.shell: bash` (Actions' bash there is
  git-bash, which is where `pwd -W` comes from), `cargo build --release --target x86_64-pc-windows-gnu`,
  then `CGO_LDFLAGS="-L$(pwd -W)/rust/target/x86_64-pc-windows-gnu/release"`. The **gnu** ABI is not a
  preference: Go's cgo on Windows links with mingw gcc, not MSVC. Only `-L` is passed, so `-limbhgo` and
  the Win32 libs still come from `link_windows.go` — the job exercises those directives instead of
  bypassing them, and it is the same shape `imbhgo-fetch -print-env` emits to a consumer.
- *The "lib set must union with sable's" worry was already answered.* The standing TODO said
  `link_windows.go` omits `-lkernel32` and `-ldbghelp` that sable adds. Reading the pinned module shows
  sable's `link_extern.go` — the file active under `-tags sable_extern_lib` — carries
  `#cgo windows LDFLAGS: -lkernel32 -lntdll -luserenv -lws2_32 -ldbghelp` itself, so cgo already collects
  the union from both packages. Ours adds `-lbcrypt` and `-ladvapi32` on top. What was never proven is
  that a real mingw `ld` resolves the combined set against a 340 MB COFF archive; that is the actual gate.
- *One deliberate PATH step.* Rust's `x86_64-pc-windows-gnu` is the **MSVCRT** mingw flavour, i.e.
  `C:\msys64\mingw64` — the `ucrt64` tree is the incompatible one — and the runner image also has
  Strawberry Perl's gcc on PATH. The C dependencies (zstd-sys) and Go's cgo must use the *same* gcc, or
  the archive's libgcc/msvcrt references disagree with the linker's, which is precisely the failure class
  this job is for. So mingw64 is prepended and a `Toolchain report` step prints `gcc -dumpmachine`.
- *`-race` is `continue-on-error`, on purpose and temporarily.* sable's job notes the race detector is
  unavailable on the fused Windows path. Rather than assume that carries over, the step runs and reports.
  One CI run answers it; then it either becomes a hard step or is deleted with a note. Everywhere else
  `-race` stays mandatory — the two-free Arrow ownership gates are the reason.
- *Still not covered by this.* The gate builds from source, so it never fetches a published asset: the
  `-print-env` consumer flow that broke a downstream release stays untested until a windows `smoke` job
  exists in `release.yml`. And the release-matrix cell stays `best_effort: true` until this job is green.

## 2026-07-28 — the windows gate's first run: it links, and it found a real hole in our error reporting

`gate-windows` went red on its first run, and the shape of the failure is the interesting part.

- *What passed.* `cargo build --release --target x86_64-pc-windows-gnu` (native, ~32 min), **`go build`
  — the link gate** — and `go vet`. So the standing worry is settled: `link_windows.go`'s directives plus
  sable's `link_extern.go` Win32 set do resolve against the 340 MB COFF archive under a real mingw `ld`.
  The archive we have been publishing as `best_effort` links.
- *What failed.* Exactly four tests, all of them the **on-disk** open path: `TestOpenReadOnly`,
  `TestOpenWith`, `TestOpsPassthrough`, `TestDurabilityReopen`, each at 0.00s with
  `imbhgo: open database at C:\Users\RUNNER~1\...\001 failed`. Everything else — the whole in-memory
  suite, streaming, cancellation, backpressure, the leak/UAF gates — passed on Windows.
- *Correction to the `-race` assumption.* The `-race` step reported step-conclusion `success`, but that
  is only `continue-on-error` masking it: the log shows it ran and produced the *same* four failures,
  with no race report. So the detector **is** available on this binding's Windows path, contrary to the
  note in sable's `verify-windows` job that we inherited. Once the open path works, `-race` should become
  the hard step and the plain run should go.
- *The real finding: we could not diagnose it, and that is our bug.* All four `imbhgo_open*` entry points
  are direct C calls whose only return is a `u64` handle, and every failure arm was `Err(_) => 0`. The
  cause — wrong permissions, `writer.lock` held by another writer, an unsupported platform — was thrown
  away in Rust, and Go invented "open database at <path> failed". That is a defect on every platform, not
  just Windows; it merely took a platform we could not run locally to make it hurt.
- *Fix.* The open entry points now take an `err_id: u64`, a caller-allocated id drawn from the same
  counter as query ids, and record the failure under it via the existing `QUERY_ERRORS` slot map; Go
  fetches it through the `OP_QUERY_ERROR` byte-Call it already uses for terminal stream errors. No new
  transport, one new parameter per entry point (`imbhgo.h` updated to match). `openFailure` composes
  "imbhgo: <what>: <cause>" and falls back to the old generic form only if nothing was recorded.
  Sample output now: `open database at /tmp/x: open error: database lock held: /tmp/x/writer.lock`,
  `open read-only database at /tmp/x/nope: open error: ... does not exist`, `storage error: I/O error:
  Not a directory (os error 20)`. Regression gates: `TestOpenErrorReportsCause` (second `Open` of a live
  path must name a cause, not end in the generic " failed") and `TestOpenWithErrorReportsCause`.
- *While refactoring, one fidelity bug avoided.* Folding the fetch into a shared `takeStoredError`
  initially swallowed the transport error `fetchQueryError` used to return, which would have reported a
  failed byte-Call as a clean end-of-stream. It returns `(string, error)` for that reason.
- *Upstream context for the next step.* imbh's own CI is `ubuntu-latest` for every job, so its on-disk
  path has never run on Windows. The writer lock uses `fs4` (cross-platform), and there is no
  path→URL conversion in imbh to blame, so the cause is genuinely unknown until the next CI run prints
  it. That run decides whether this is ours to fix, an upstream issue to file, or a documented skip.

## 2026-07-28 — the error-slot map did leak, on abandoned streams (found by asking, not by a test)

Prompted by a review question about `takeStoredError`'s thread safety. It is safe — the map is
`Mutex`-guarded, the fetch is a `remove` (take-once), and every id comes from the single `queryCtr`,
which is *why* opens reuse the query counter rather than getting their own: a second counter would hand
out colliding ids into a shared map. But the follow-up question — "so then don't they leak?" — was the
right one, and the answer was yes.

- *The reachable leak.* `fetchQueryError` is called only from `finish`, and `finish` runs only when
  `Next` reaches end-of-stream (or an import error). A caller that abandons a stream — `Close` without
  draining, i.e. a cancelled request handler or an early return under `defer rows.Close()` — never runs
  `finish`. If the handler had already recorded a terminal error, that entry was held until the process
  exited. Plan errors make this trivially reachable: they are stored the moment the handler starts,
  before Go pulls anything.
- *Reproduced before fixing.* A probe that queries `SELECT * FROM no_such_table`, waits for
  `imbhgo_pending_query_errors()` to reach 1, then `Close()`s without draining: the count stayed at 1
  indefinitely. Now `TestAbandonedStreamClearsErrorSlot`, with `TestDrainedStreamKeepsItsError` guarding
  the other side (a drained stream's `Err()` must survive `Close`, and `Close` stays idempotent).
- *Fix.* `Rows.Close` clears the slot when the stream never ended, guarded by `r.ended` so the drained
  path — where `finish` sets `ended` *before* calling `Close` — does not pay a second byte-Call. The
  message is discarded rather than stored into `r.err`: `Err` is documented as meaningless before
  iteration ends, and the point here is slot hygiene, not reporting.
- *Residual window, left open deliberately and documented at the call site.* If the handler records an
  error *after* Close's fetch, nothing claims it. Rust already avoids this for the common case — a send
  to a dropped receiver returns without storing — so the window needs a scan/export error computed
  concurrently with the abandon. Closing it properly means skipping the store once `tx.is_closed()`, at
  roughly a dozen store sites; `TestNoLeak`'s `pendingQueryErrors() == 0` assertion is the tripwire that
  would justify that work.
- *Note on what the existing gate did and did not prove.* `TestNoLeak` has always asserted the pending
  count is zero, and it passed — because the streams it abandons do not also fail. A leak gate only
  covers the paths it walks.
- *Not affected: the new open path.* `openFailure` always fetches, so a failed open cannot strand a
  slot; the only loss there is a transport failure on the fetch itself.

## 2026-07-28 — what the windows gate found: an upstream Unix-only durability idiom (imbh#3)

With the open error finally crossing the FFI boundary, the second `gate-windows` run named the cause in
one line, on all five durable-DB tests:

```
imbhgo: open database at C:\Users\RUNNER~1\...\001: storage error: WAL dir fsync: Access is denied. (os error 5)
```

- *Root cause, upstream.* `imbh-storage`'s `fsync_dir` (`crates/imbh-storage/src/wal.rs:315`, identical in
  the published `0.1.0` and `main` @ `bd8e359`) does `File::open(dir)` + `sync_all()` — the Unix idiom for
  making a newly created file's *directory entry* durable. Windows refuses to open a directory as a file
  without `FILE_FLAG_BACKUP_SEMANTICS`, so it returns `ERROR_ACCESS_DENIED`. The first call site is fresh-DB
  first-segment creation (`wal.rs:357`), which is why *every* durable open fails and why it fails at 0.00s.
  The other is rotation (`wal.rs:421`).
- *Filed as [moriyoshi/imbh#3](https://github.com/moriyoshi/imbh/issues/3)* with the `#[cfg(windows)]`
  no-op fix and the SQLite/LMDB/RocksDB precedent (NTFS journals the metadata; a directory handle cannot
  be flushed with `FlushFileBuffers` even with the backup-semantics flag — flagged in the issue as the one
  claim not verified here, since it decides no-op vs. flag).
- *Why it survived to a release.* Every job in imbh's `ci.yml` is `ubuntu-latest`. A single
  `windows-latest` `cargo test` on `imbh-storage` would have caught it at first-segment creation. The
  triple itself builds fine — this is one Unix-shaped call, not a port.
- *What this says about the gate.* It paid for itself on its first two runs: it proved the link (the thing
  the standing TODO doubted) and found a genuine platform defect nobody knew about, in a cell we had been
  *publishing* as `best_effort` for two releases. Note the ordering that made it cheap: run 1 said
  "failed", run 2 named the cause — the error-surfacing fix in between is what turned an opaque red into a
  one-line diagnosis, which is the argument for never letting an FFI boundary swallow an error.
- *Also settled: `-race` works on Windows.* Its step-conclusion `success` was `continue-on-error` masking
  an identical failure with no race report. Once the suite passes there, `-race` becomes the hard step and
  the plain run goes — the note inherited from sable's `verify-windows` job does not apply to this binding.
- *Status.* `windows/amd64` is in-memory-only until an imbh release carries the fix. Open decision, for the
  user: skip the five durable-DB tests on Windows and merge the gate green now, or hold the PR until imbh
  ships and we re-pin. Everything else on Windows passes: streaming, cancellation, backpressure, the Arrow
  leak/UAF gates, the whole in-memory surface.

## 2026-07-28 — imbh 0.1.1 re-pinned: the Windows blocker is fixed upstream, `-race` promoted

`imbh#3` was fixed and published within hours of being filed, so no test skip was ever needed.

- *The upstream fix* (`ba448cd`, published as `imbh`/`imbh-core`/`imbh-lgtm`/`imbh-storage` `0.1.1`) is the
  `#[cfg(windows)]` no-op, and it landed at **two** sites, not one: `wal.rs`'s `fsync_dir` (which our
  report found) and a second in `imbh-storage/src/lib.rs`'s Parquet/manifest write path (which it missed —
  the report generalized from one stack). Upstream's comment is more careful than our issue text was: it
  spells out that `FlushFileBuffers` takes a *file* handle and the volume-wide flush needs administrator
  rights, so a library has no directory-fsync primitive at all on Windows; and it flags the manifest site
  as the more exposed of the two, since a durable manifest edit pointing at a lost rename is a dangling
  reference rather than merely lost data. That trade is now documented in imbh's ARCHITECTURE.md §7.
  Upstream also added a Windows CI job — the systemic gap the issue pointed at.
- *Re-pin mechanics, worth remembering.* The declared requirements are caret ranges (`"0.1.0"` = `^0.1.0`),
  so the actual pin lives in `Cargo.lock` and `cargo update -p imbh -p imbh-core -p imbh-lgtm` was the
  whole functional change; cargo's semver unification keeps the `imbh-core` instance shared within `0.1.x`
  automatically, so the lockstep worry in the Cargo.toml comment does not bite for a patch bump. The
  declared versions were bumped to `0.1.1` anyway, along with every doc that named `0.1.0` as the current
  pin (`AGENTS.md`/`CLAUDE.md` — a symlink to it, `ARCHITECTURE.md`, `OVERVIEW.md`, `PLAN.md`, `TODO.md`,
  `README.md`), because a stale version in a prescription doc is the kind of thing that gets copied.
- *`-race` promoted on the Windows leg.* It went in as `continue-on-error` on the inherited assumption
  (from sable's `verify-windows` note) that the detector is unavailable on the fused Windows path.
  Measurement beat the assumption: it ran and failed identically to the plain run, with no race report. So
  it is now the hard step and the plain `go test` it hedged against is gone.
- *Not promoted: the release-matrix cell.* `windows/amd64` stays `best_effort: true`. The standing
  condition for promotion was a windows `smoke` job, and this gate is not one — it builds from source and
  never fetches a published asset, so the `-print-env` consumer flow that broke a downstream release
  remains untested. Worth keeping those two distinct: "the archive links and the suite passes" is what the
  gate proves; "a consumer can fetch and use the published archive" is what smoke would.

## 2026-07-28 — the windows `smoke` job: gating the consumer flow, not just the build

`ci.yml`'s `gate-windows` proves the archive builds, links and passes the suite — from **source**. It
never fetches a published asset, so the flow that actually broke a downstream release (`imbhgo-fetch
-print-env` into git-bash) stayed ungated. Added `windows/amd64` to `release.yml`'s existing `smoke`
matrix, which is where that flow lives.

- *Why a windows runner catches it and nothing else does.* Actions' `shell: bash` on `windows-latest` is
  git-bash. That is the shell the regression was invisible in: `set VAR=…` there is the POSIX builtin
  that assigns positional parameters, so it succeeds, exports nothing, and returns 0 — the `eval` cannot
  fail. Running the documented one-liner in that shell *is* the gate.
- *Made the failure legible.* The job now asserts `CGO_LDFLAGS` is non-empty right after the `eval` and
  dumps `fetch-env.sh` if not, instead of letting an empty variable surface as a bewildering link error
  three steps later — which is how the downstream consumer experienced it.
- *The smoke program now opens a durable DB too.* It only ever opened in-memory, and in-memory is exactly
  the subset that kept working on Windows while imbh#3 broke every on-disk open. A smoke that stops at
  in-memory would have published that release green. Two lines, and it is the line that would have caught
  it — worth remembering as a general shape: a smoke test that exercises only the portable subset gates
  nothing about the platform-specific part.
- *Validated before landing, as far as is possible off-Windows.* The step body was extracted verbatim from
  the YAML and run on Linux against the published `v0.1.1` asset: fetch → `eval` → assertion → `go build`
  → both opens, green. What that cannot cover is the git-bash dialect itself and the mingw link, which
  only the real cell will exercise on the next tag.
- *Two small platform details.* `go build -o smoke` writes a file named exactly that, and Windows will not
  execute it without `.exe`, so the output name is now conditional — written as an `if`, not
  `[ … ] && out=…`, which under `set -e` would abort the script when the condition is false. And the
  runner needs MSYS2's mingw64 (the MSVCRT flavour matching `x86_64-pc-windows-gnu`) ahead of Strawberry
  Perl's gcc on PATH, same as the CI gate.
- *Still not promoted.* The release matrix keeps `best_effort: true` on the windows build cell. Its stated
  promotion condition — a windows smoke job — is now met, so this is a deliberate one-line follow-up
  rather than a missing prerequisite. While the flag stays, a failed windows build lets `publish` proceed
  without the asset and this smoke job fails on the missing download: louder than the silence it replaces,
  but failing fast at build is better.

## 2026-08-01 — imbh 0.2.0 re-pinned: the flush scheduler is now a binding option

Followed the upstream `v0.2.0` release (published to crates.io 2026-07-30). `imbh`/`imbh-core`/`imbh-lgtm`
move together to `0.2.0`, keeping the lockstep that makes `imbh-core` a single crate instance; the whole
`imbh*` tree in `rust/Cargo.lock` resolves to `0.2.0`. The release is **API-additive for us** — the facade's
only public-surface changes are a new `FlushGauges` re-export and `DbBuilder::flush(FlushPolicy)` — so the
version bump alone compiled, passed clippy, and passed the full `-race` suite untouched.

- *What is actually new for a binding consumer.* 0.2.0 splits a decision that used to be one knob.
  `Maintenance` chose *who* runs the background loop; the new `FlushPolicy` chooses *when* that loop seals
  the mutable buffer. The triggers OR together (periodic, buffered heap, buffered rows, on-disk WAL size,
  idle) and `tick` sets the evaluation cadence. Before this, the seal cadence *was* the maintenance
  interval, so a host that wanted hourly retention was forced into hourly sealing.
- *Exposed as one spec string, not five fields.* `DbOptions.Flush` carries imbh's own spec syntax
  (`"interval=5s,wal=64MiB"`, or `"manual"`), parsed on the Rust side by `FlushPolicy: FromStr`. Mirroring
  the five triggers as five JSON fields would have meant re-deriving upstream's defaulting and unit parsing
  in the wire struct and keeping it in sync forever; one string keeps the semantics owned upstream, and it
  is the same value an operator already writes for `imbhd`'s `IMBH_FLUSH`.
- *Unset is not the same as default — the one subtle part.* `build_db` only calls `.flush()` when the spec
  is non-empty. Leaving the builder untouched resolves upstream to `FlushPolicy::default().or_interval(
  maintenance interval)`, i.e. the historical behavior; passing an explicit `FlushPolicy::default()` would
  instead install a policy with **no periodic trigger at all**. Guarding on the empty string is what keeps
  the zero value of `DbOptions` byte-for-byte the 0.1.x behavior.
- *A malformed spec fails the open.* Deliberately unlike the neighboring `compression`/`wal_mode`/`refresh`
  tags, which silently keep their default on an unrecognized value. `FromStr::Err` is `imbh::Error`, so `?`
  in `build_db` carries the reason out through the existing open-error slot with no new plumbing, and the
  Go caller sees e.g. ``config error: flush policy: unknown key `bogus` (expected interval/buffer/rows/wal/
  idle/tick)``. A cadence typo that silently ran a different cadence is the failure this avoids — the same
  reasoning upstream applied to `imbhd` startup.
- *The regression gate is behavioral, not just a round-trip.* `TestFlushPolicySealsOnItsOwnClock` opens with
  a **one-hour** maintenance interval and `flush="interval=50ms,tick=10ms"`, ingests, and polls `Stats()`
  until `BufferRows == 0 && SegmentRows == N` — never calling `Flush()`/`Maintain()`. It can only pass if
  the seal cadence is genuinely independent of the retention cadence, so it fails on 0.1.x by construction.
  `TestFlushPolicyManualDisablesSealing` is its inverse: a 20 ms maintenance interval (short enough that an
  unset policy would have sealed inside the window) plus `flush="manual"` must leave the buffer untouched,
  then seal on an explicit `Flush()`.
- *`WalMode::Interval(d)` became real, for free.* Upstream notes it previously fsynced only opportunistically
  on `flush`/`close`, because no timer existed to honor it; the new scheduler is that timer. The binding has
  always exposed `WalMode: "interval"`, so this is a behavior fix that lands for existing callers with no
  binding change — but only when `MaintenanceBackgroundNs` is set, since that is what starts the scheduler.
- *A trap worth naming, unchanged by this release.* imbh's default `Maintenance` is `Manual`, so a
  `DbOptions` that leaves `MaintenanceBackgroundNs` at 0 has **no scheduler at all**: nothing seals, the WAL
  is never reclaimed, and `Flush` is now documented to say so on both fields. This is exactly the bug 0.2.0
  fixed *in `imbhd`* (it had opened with the library default and never sealed); the binding hands that same
  decision to its embedder, which is right, but it should not be silent. Documented on both option fields
  rather than changed — flipping the default would be a behavior change no caller asked for.
- *Not followed.* 0.2.0's other headline items are downstream of the library and do not reach this binding:
  the MCP endpoint and stdio transport (`imbh-mcp`, `imbh-server`, `imbh-tui`), the axum/hyper rewrite, the
  Docker log driver, CD artifacts. `FlushGauges` (the new `imbh-storage` re-export behind
  `Storage::flush_gauges` — buffered bytes/rows plus the idle clock) is *not* surfaced: `DbStats` already
  carries `BufferBytes`/`BufferRows`, and the gauges' distinct value is the idle clock, which only matters
  to a host implementing its own scheduler. Left for when something needs it.
- *imbh-go's own release version is untouched.* `internal/release.Version` stays `v0.1.1`; that axis is the
  binding's published asset tag, not the dependency pin, and bumping it is a release decision.

## 2026-08-01 — imbh 0.3.0 re-pinned: `service.name` became a usable group-by / filter key

Followed the upstream `v0.3.0` release (tagged and published to crates.io 2026-08-01). `imbh`/`imbh-core`/
`imbh-lgtm` move together to `0.3.0`, keeping the lockstep that makes `imbh-core` a single crate instance;
the whole `imbh*` tree in `rust/Cargo.lock` resolves to `0.3.0` (`imbh-index`, `-otlp`, `-proto`, `-query`,
`-storage` came along transitively). **No signature changed** — the bump alone compiled, and clippy and the
full `-race` suite passed with no glue edit. What changed is *behavior*, and it is worth a gate.

- *The fix, in binding terms.* `service.name` is an OTel **resource** attribute that imbh lifts into the
  built-in `service` column at ingest; it is never a record `attributes` entry. Every typed builder funnels
  a group/filter key through `SqlParams::attr_field`, which until 0.3.0 had only two branches — promoted
  dictionary column, else `json_get_str(attributes, $key)`. `service.name` took the second and evaluated to
  NULL on every row. 0.3.0 adds a `builtin_column` branch ahead of both, resolving `service.name` *and*
  `service` to `CAST(service AS VARCHAR)`. Fixing the funnel fixes every caller, so the binding inherits it
  across `LogVolumeBy`, `MetricQuery.GroupBy`, `SpanMetricsQuery.GroupBy`, and the whole `LogQuery` attribute
  predicate set (`AttrEq`, `AttrExists`, the numeric/regex/set variants) with zero changes in `rust/src`.
- *Why the old behavior was worth a release.* Both failure modes were **silent**. A filter on `service.name`
  matched nothing; a group-by collapsed every service into one `{"service.name":""}` series with the counts
  merged — and a NULL attribute is a legitimate result, so nothing anywhere could tell that apart from "no
  such attribute". Upstream's own MCP tool descriptions had been written around the bug ("to split by
  service, call once per service"), which is how a data bug becomes a documented API constraint.
- *The gate needs two services.* New `service_name_test.go` pins all three group-by surfaces plus the filter
  path. Every case ingests **two** services deliberately: a single-service fixture cannot distinguish a
  working breakdown from the collapsed one — both yield one series with the full count — which is exactly
  why upstream's original smoke test missed this. Verified against the old pin by temporarily downgrading to
  `0.2.0` and rebuilding: all three fail, and they fail *descriptively* (`map[{"service.name":""}:3]`,
  `series by service.name = map[:30]` — the two gauges averaged into one series — and `map[:3]` for RED).
  Both spellings are asserted on the log path, since the column name is as legitimate an input as the OTel
  key and they resolve through the same new branch.
- *`CountLogs` is the right probe for the filter half.* It is a `count(*)` over the filter with no row
  materialization, so `AttrEq{"service.name":"cart"} == 2` and `AttrExists{"service.name"} == 3` state the
  claim (rows matched, rows seen as having the key) without threading a `Rows` drain through the assertion.
- *Ordering note carried from upstream.* The built-in branch deliberately wins over a configured `Promote`.
  A promoted key cannot shadow `service` (`promoted_columns` drops reserved names), and a promoted
  `service.name` column would be materialized over record `attributes` and be all-NULL for the same reason.
  So a `DbOptions.Promote` containing `service.name` is now harmless rather than actively wrong — worth
  knowing if a caller added it as a workaround for the old behavior.
- *Not followed.* 0.3.0's remaining headline items sit downstream of the library and do not reach this
  binding: the new `imbh-mcp` crate with MCP over stdio (`imbh-tui --mcp-stdio`) and over `POST /mcp`, the
  axum/hyper rewrite of `imbh-server` with its body/connection/timeout limits, gzip request bodies, and the
  `imbh-tui` module split. None are in `imbh`/`imbh-core`/`imbh-lgtm`, the only three crates we link.
- *Still open, unchanged by this release.* `FlushGauges` remains unsurfaced (see the 0.2.0 entry and
  `TODO.md`).
- *The module release moves too, this time.* `make release VERSION=v0.3.0` bumps `internal/release.Version`
  `v0.2.0` → `v0.3.0` along with the version references in `README.md` and `cmd/imbhgo-fetch`. That axis is
  the binding's published-asset tag and stays independent of the dependency pin in principle; the numbers
  coinciding here is the release decision, not a rule. Tagging is still a separate manual step — pushing
  `v0.3.0` is what triggers the prebuilt cross-build.

## 2026-08-05 — imbh 0.5.0 re-pinned: a duplicate-timestamp policy, and two counters that finally move

Followed the upstream `v0.5.0` release (published to crates.io). `imbh`/`imbh-core`/`imbh-lgtm` move
together to `0.5.0`, keeping the lockstep that makes `imbh-core` a single crate instance; the whole
`imbh*` tree in `rust/Cargo.lock` follows transitively. sable is untouched at `0c6fe56` — this is an
imbh-only bump. Unlike the 0.3.0 bump, this one is not signature-neutral: it needed glue in both
`rust/src/lib.rs` and the Go wire structs.

- *What actually reached us.* Two of 0.5.0's three breaking edges touch the binding, and the third does
  not. `DbStats` gained `ingest_rejected` → mirrored into `DbStatsWire` and `DbStats.IngestRejected`.
  `DbBuilder::duplicates(Duplicates)` is new → surfaced as `DbOptions.Duplicates`. `SemanticError` became
  `#[non_exhaustive]` with a `DuplicateTimestamp(String)` variant, and that one cost nothing: the glue
  only ever *formats* imbh errors (`e.to_string().into_bytes()`), never matches them, so the exhaustive
  match a `#[non_exhaustive]` enum breaks does not exist here. Worth keeping that way — the error path's
  "format, never match" shape is what makes upstream error-enum growth a non-event for this binding.
- *`Receipt.Rejected` was already plumbed and always zero.* `encode_receipt` has carried `rejected` in
  bytes 8..16 of the fixed 26-byte record since M2, and Go has decoded it into `Receipt.Rejected` just as
  long. Before 0.5.0 no imbh policy could make it non-zero, so the field was a correct-but-dead mirror of
  an upstream counter. `Duplicates::Reject` is the first thing that moves it — no ABI change, no
  re-encode, the existing wire simply started carrying information.
- *Surfaced as a spec string, following `flush`.* `DbOptionsWire.duplicates` is parsed by imbh's own
  `Duplicates: FromStr` (`error_on_read` | `last_wins` | `reject[,recent=N]`), so the binding stays out of
  the business of enumerating policy variants and inherits new modes for free. A malformed spec fails the
  open rather than falling back — the second such field after `flush`, and for a sharper reason: a typo
  silently resolving to the default would leave ingest accepting exactly the repeats the caller asked to
  drop, and nothing would say so until some later PromQL query failed. One difference from `flush` worth
  recording, since the guard there is load-bearing and here it is not: for `flush`, unset ≠
  `FlushPolicy::default()`, so skipping the setter is semantically required; for `duplicates`, unset and
  an explicit `ErrorOnRead` are the same value, so the `is_empty()` guard only avoids a pointless parse.
- *The gate is `duplicates_test.go`, and it starts with the bug.* `TestDuplicatesDefaultFailsTheRead`
  pins the *unfixed* behavior — ingest takes both points, the PromQL read fails — because that is what
  gives the two remedies meaning, and because it is the test that would notice a future imbh silently
  collapsing duplicates by default. It also asserts the diagnostic names the metric: 0.5.0's whole point
  on the read path is that the error identifies the metric, the label set and the instant, so a bare
  "query failed" would be a regression even though the query still fails.
- *`last_wins` is tested against pre-existing bad data, deliberately.* The test writes the duplicates
  under the *default* policy, flushes, closes, then reopens with `last_wins`. Ingesting under the policy
  that rescues the read would prove nothing about the case that matters — a database that already holds
  duplicates, which upstream calls out as the only situation no ingest-side policy can repair.
- *The replay case is the subtle one.* `TestDuplicatesRejectSurvivesWalReplay` closes without a flush, so
  the accepted points sit in the WAL tail, then reopens under `reject`. Upstream's guard is process-local
  and starts empty at every open, and the WAL stores the raw OTLP body — so replay re-derives the tail
  with a guard that has forgotten everything. That is deliberate and is the property to protect: an empty
  guard is strictly *more* permissive, so replay can never drop a row the writer kept. A per-series
  `last_timestamp` rule (the obvious implementation) would be order-sensitive and could reject on replay
  what the writer accepted, i.e. lose data. The test asserts the accepted points survive the round trip.
- *The guard keys on the pair, and the test says so.* After the repeat is rejected, a point at a
  *different* instant on the same series must still be accepted — otherwise the policy would have
  degraded into "one point per series". Cheap assertion, and it is the failure mode a naive
  implementation actually has.
- *Not followed.* 0.4.0 sat between the two pins and reaches nothing we link: the new `imbh-head` crate
  and `imbh_server::head` routes, `imbh-tui --url` remote mode, and the TUI navigation/waterfall work.
  Its one breaking change (`imbh_tui::cli::Mode::Tui` carrying `Source`) is in a binary crate. 0.5.0's
  Docker log-driver plugin publishing is likewise packaging, not library. Nothing in `imbh`/`imbh-core`/
  `imbh-lgtm` beyond what is listed above.
- *Also fixed upstream, invisibly to us.* 0.5.0 fixes a metric recorded as **both** a gauge and a sum
  tripping the duplicate-timestamp rejection on a well-formed database (instant selectors query both
  tables and concatenate, and the derived label set does not distinguish instrument kind). No binding
  change; a caller emitting one metric name as two instrument kinds simply stops seeing spurious errors.
- *Still open, unchanged by this release.* `FlushGauges` remains unsurfaced (see the 0.2.0 entry and
  `TODO.md`).
- *The module release does not move here.* `internal/release.Version` stays `v0.3.0`: the binding's
  published-asset tag is an independent axis, and cutting one is an explicit `make release` + tag push,
  not a consequence of a dependency bump. The 0.3.0 entry's coincidence was a release decision, not a
  rule.

**What landed.** Rust: `rust/Cargo.toml` (three pins `0.3.0` → `0.5.0`, and the comment block rewritten
to record what each release since 0.1.1 bought us); `rust/Cargo.lock` (the whole `imbh*` tree, 8 crates,
follows); `rust/src/lib.rs` (`DbStatsWire.ingest_rejected` + its mapping in `stats_handler`,
`DbOptionsWire.duplicates` + its arm in `build_db`, and the two doc comments that enumerate which option
strings are unforgiving). Go: `ops.go` (`DbStats.IngestRejected`), `admin.go` (`DbOptions.Duplicates`),
new `duplicates_test.go` (5 cases), `flush_policy_test.go` (its "the one place an options string is not
forgiving" comment is now "one of two"). Docs: `README.md` capability table, `ARCHITECTURE.md`,
`AGENTS.md`, `.agents/docs/OVERVIEW.md`, `.agents/docs/PLAN.md`.

**Gate.** Full standard gate green on linux/amd64: `cargo build --release`, `cargo clippy --release
-- -D warnings`, `gofmt -l` (clean), `go build`, `go vet`, `go test -tags sable_extern_lib -race ./...`
including the three leak / UAF gates. The Rust bump compiled before any glue was written — the
`ingest_rejected` and `duplicates` work is *additive surface*, not repair, which is why nothing in the
existing suite moved.

**A drift correction found along the way.** `ARCHITECTURE.md`'s dependency-sourcing paragraph still said
the `imbh*` crates were "pinned in lockstep at `0.1.0`" — it had been missed by the 0.1.1, 0.2.0 and
0.3.0 bumps while the dependency-tree diagram three lines above it was updated each time. Two places
stating the same pin, one of them not in the diff you look at when bumping. Fixed both here; the lesson
for the next bump is to grep the version string across the docs rather than editing the block you
remember. `internal/release.Version` and the `@v0.3.0` examples in `README.md` / `cmd/imbhgo-fetch` are
*not* that drift — they are the binding's own published-asset tag, deliberately left where they are.

## 2026-08-07 — the `v0.5.0` release failed the version gate, and why the fix is `v0.5.1`, not a retag

**What happened.** The `v0.5.0` tag was pushed at `c635bad` (the 0.5.0 deps merge) and every one of the
seven build cells failed in ~30s at the same step, "Resolve version" (run 30967137791). The step is the
guard in `.github/workflows/release.yml` that compares the pushed tag against the compiled-in constant:

```
::error::tag v0.5.0 != internal/release.Version v0.3.0
```

The guard was right and did its job. `internal/release.Version` was still `v0.3.0` because the 0.5.0
deps PR deliberately left it there — the entry above says so explicitly ("*The module release does not
move here*"), on the reasoning that the binding's published-asset tag is an independent axis moved by an
explicit `make release` + tag push. That reasoning is sound; what was missing is that the tag push then
happened anyway, without the `make release` half that was supposed to precede it. The two-step protocol
was documented and then only half-executed.

**Why the obvious fix is wrong.** The reflex is to bump `Version` to `v0.5.0` and move the tag. That
does not work here, and the reason is worth writing down because nothing in the repo says it yet:

```
$ curl -s https://proxy.golang.org/github.com/moriyoshi/imbh-go/@v/v0.5.0.info
{"Version":"v0.5.0","Time":"2026-08-05T01:40:53Z","Origin":{...,"Hash":"c635badcf1ea6cdaac4484497bbc62742708d525",...}}
```

`proxy.golang.org` has already cached `v0.5.0` → `c635bad` **immutably**. A moved tag would not change
what `go get github.com/moriyoshi/imbh-go@v0.5.0` serves — it would keep serving the old tree forever —
and for anyone resolving outside the proxy the new tree's hash would disagree with the entry
`sum.golang.org` already holds, which surfaces as a checksum-mismatch security error rather than a
recoverable failure. Note that this happened even though the release *failed*: the proxy learned the
version from the tag existing, not from the workflow succeeding. `scripts/bump-version.sh`'s
`FORCE=1` escape hatch ("only if you intend to retag") is therefore safe only in the window before the
tag becomes publicly resolvable, which for a pushed tag is minutes at best. Treat a pushed tag as
permanent.

**What landed.** The bump to `v0.5.1` across the three files `scripts/bump-version.sh` sweeps:
`internal/release/release.go` (the load-bearing `const Version`, plus three doc-comment examples),
`cmd/imbhgo-fetch/main.go` (package doc + the `-version` flag help), and `README.md` (the quickstart and
the two Windows shell-dialect variants). Nothing else changed — no Rust, no glue, no test. `v0.5.1` over
`v0.6.0` keeps the association with imbh `0.5.0` intact, since the dependency pin is unchanged from
`c635bad`; the patch digit is carrying a release-plumbing fix, which is exactly what it is for.

The bump was applied by hand rather than via `make release VERSION=v0.5.1`, because the local sandbox
declined to execute the script; the resulting diff was checked against what the script's sweep specifies.

**Gate.** `gofmt -l` clean, `go build`, `go vet`, `go test -tags sable_extern_lib -race ./...` all green
(the root suite including the three leak / UAF gates, and `cmd/imbhgo-fetch`). The cargo legs were not
run and do not apply: `rust/` is untouched by a version bump.

**The debris `v0.5.0` leaves behind.** The tag, an assetless GitHub release, and a proxy-resolvable
module version all still exist and cannot be withdrawn. `go get ...@v0.5.0` will succeed and then
`imbhgo-fetch` will 404 on every asset, because the build matrix never produced one. Deleting the empty
GitHub release does not change that. This is a dead version; the README pointing at `v0.5.1` is the only
steer available.

**For the next release.** The gate that failed here is the *last* line of defence, and it fires only
after a tag is pushed — i.e. after the point of no return described above. The cheap fix is for a tag
push to stop being able to disagree with the tree: have CI check `internal/release.Version` against the
tag on the *PR*, or have the release workflow read the version from the tag alone. Filed in `TODO.md`.

## 2026-08-07 — imbh 0.6.0 re-pinned: the arrival clock, and two engine fixes reachable from Go

Followed the upstream `v0.6.0` release (published to crates.io). `imbh`/`imbh-core`/`imbh-lgtm` move
together to `0.6.0`, keeping the lockstep that makes `imbh-core` a single crate instance. sable is
unchanged — `0c6fe56` is still upstream `main`'s head, so nothing on the Go side of the pin moved.

**The bump was free; the surface was not.** `cargo build --release` on the three bumped pins compiled
the existing glue untouched, before a line was written. Unlike 0.5.0, 0.6.0's breaking edges all land in
crates this binding sits above (the Docker log-driver plugin's `propagatedMount` provisioning and VRL
remap, and the `/stats` serializer converging on `imbh_head::dto::Stats` with a `null` durable LSN) — we
consume neither `imbh-server` nor `imbh-head`. What reached us is one additive facade API and two fixes.

- *The arrival axis (`LogQuery::observed_after` + `LogOrder`).* This is the release's one item for us,
  and it is worth more than its diff. A record carries two clocks and OTel says so; imbh has stored
  `observed_time` on every log row all along, and the `SELECT` projection already carried it — what was
  missing was the ability to *filter* and *order* by it. Without that, a follow loop can only watermark
  on event time, and event time is **not monotone in arrival**: ingest lands a line up to one batch
  interval after it was emitted, and a trusted in-line timestamp can push the gap arbitrarily wide. So a
  loop that advances `Start` past the newest event time it has delivered drops any record that was
  emitted before that mark and arrived after it — silently, permanently, with no diagnostic. Arrival
  order cannot be overtaken that way, which is the whole argument for the axis.
- *Duplicate metric points in the **typed** reads.* 0.5.0 gave `last_wins` its read-time collapse for
  PromQL only; `MetricsApi::range`/`instant` still aggregated both points, so a duplicated gauge came
  back as the *average* of the pair and a duplicated sum as their sum — numbers never recorded, from an
  API the binding exposes as `QueryMetricsTyped` / `QueryMetricInstant`. 0.6.0 wraps the scan in a
  `ROW_NUMBER()` dedup partitioned by the series key, picking the survivor by the same total order on
  the value (largest first, NaN last) §10.5.1 already specified — so the answer is a pure function of
  the stored samples rather than of scan order. No glue change; a Go-visible behavior change.
- *Compaction across a promoted-key change.* `concat_batches` takes columns **positionally**, and
  compaction handed it the *first* segment's schema, so changing the promote set between two seals in
  one UTC day could panic, silently truncate the later segments' promoted columns, or silently merge two
  differently-named columns under the first segment's name — and it wrote the result back. Both knobs
  that reach this are on our surface (`DbOptions.PromoteKeys`, `Compact()`), which is what makes it
  worth a binding-level gate rather than a note.

**The one design judgement.** `build_log_query` became **fallible** (`Result<imbh::LogQuery, String>`),
which rippled to all four handlers that share `LogQueryWire`. The alternative — map an unrecognized
`order_by` to the default — is the cheaper diff and the wrong answer: a typo'd axis in a follow loop
would quietly downgrade it to the event clock and reintroduce precisely the dropped-record bug the axis
exists to fix, with the loop still looking like it worked. Validating in Go instead was rejected for the
opposite reason: it would put the enum mapping in two places, and the Rust side is where the imbh enum
actually lives. The error names the rejected axis, and all four surfaces are asserted to reject.

**A test expectation that was wrong, and the doc that said so.** The first cut of the compaction gate
asserted that after promoting `tenant` between two seals, a `tenant=acme` predicate matches the rows
sealed *before* the promotion. It returned 0. That is imbh's documented, deliberate behavior, not the
compaction bug leaking: its `ARCHITECTURE.md` §6.1 says the null-fill "is **not** a back-fill" — a
promoted column is projected from `attributes` at ingest only, so pre-promotion rows keep a NULL column
through compaction, and a promoted-key predicate misses them exactly as it did before compaction ran.
That asymmetry is what makes compaction answer-preserving, and it is sharp: the same key answers
differently depending on whether it is promoted in the *reopened* database (promoted → dictionary
column, not promoted → `json_get_str` over the JSON, which sees every row). The test now pins both
readings per segment order, so the binding notices if either ever changes. The attributes JSON carries
the value in every case, which is what the row-level assertions check — and is also the mislabeling
detector, since the pre-0.6.0 silent-merge failure preserved the row count.

**What landed.** Rust: `rust/Cargo.toml` (three pins `0.5.0` → `0.6.0`, comment block extended with what
0.6.0 buys and what it breaks elsewhere); `rust/Cargo.lock`; `rust/src/lib.rs` (`LogQueryWire`
`observed_after`/`order_by`, `build_log_query` → `Result`, and its four call sites). Go: `query.go`
(`LogQuery.ObservedAfter`/`OrderBy`, the `LogOrder` type and its two constants), `results.go`
(`LogEntry.ObservedTime`, decoded from the always-present projection column), `admin.go` (the
`Duplicates` doc comment now records that `last_wins` reaches the typed reads too). Tests: new
`observed_time_test.go` (ordering incl. NULL placement both directions, the strict bound across all four
wire surfaces, a three-poll tailer delivering a late arrival exactly once while asserting the event-time
watermark misses it, and the unknown-axis rejection on all four), new `compaction_schema_test.go` (both
segment orders), `duplicates_test.go` +1 case (typed range/instant collapse). Docs: `README.md`
(capability rows + a "Tailing logs on the arrival clock" section with the loop), `ARCHITECTURE.md`
(as-built bullet + pin), `AGENTS.md`, `.agents/docs/OVERVIEW.md`, `.agents/docs/PLAN.md`.

**Gate.** Full standard gate green on linux/amd64: `cargo build --release`, `cargo clippy --release
-- -D warnings`, `gofmt -l` (clean), `go build`, `go vet`, `go test -tags sable_extern_lib -race ./...`
including the three leak / UAF gates. Nothing in the existing suite moved — the axis is additive and the
two fixes are engine-side.

**Following the last entry's lesson.** That entry closed by saying the next bump should grep the version
string across the docs rather than editing the block you remember. Done: `grep -rn "0\.5\.0"` over
`*.go`/`*.md`/`*.toml` found all five doc sites plus the two Go comments, and no pin drifted this time.
The `@v0.3.0` examples in `README.md` / `cmd/imbhgo-fetch` and `internal/release.Version` remain the
binding's own asset tag and are deliberately untouched.

**Two mechanics worth knowing before writing the next observed-time test.** Both were established
while building `observed_time_test.go` and are not obvious from the Go surface.

- *The arrival clock is caller-controlled, verbatim.* `imbh-otlp` maps the record's
  `observed_time_unix_nano` straight through as `nonzero(...)` — no receipt-time substitution, and `0`
  becomes a stored NULL rather than "now". So an OTLP fixture can set the two clocks *independently*
  and get a fully deterministic disagreement between event order and arrival order, including the NULL
  case, with no sleeping and no wall-clock dependence. That is what let the tailer gate assert an exact
  delivery sequence rather than a timing-tolerant one. A test that instead relied on ingest to stamp
  arrival would have had neither property.
- *`decodeLogEntries` is shared with the LogQL line path.* `LogEntry.ObservedTime` was added to the one
  decoder used by both `QueryLogsTyped` and `QueryLogQLLines`. It is safe by construction rather than by
  coincidence: `columnsByName` yields a nil `arrow.Array` for a column the projection lacks, and
  `int64At` returns 0 for a nil column, so a LogQL projection without `observed_time` decodes as the
  same 0 an absent OTLP `observed_time` produces. Worth keeping in mind if a future field needs to
  *distinguish* "column absent" from "value NULL" — the current readers deliberately collapse both.

## 2026-08-09 — v0.7.0 prep: the imbh 0.7.0 re-pin, `MetricDimensions`, and closing the pre-tag version hole

**Why this release has content at all.** `main` was byte-identical to the `v0.6.0` tag — zero commits
since — so "prepare v0.7.0" could have meant a version bump over an unchanged tree. It does not, for
the reason every previous release here followed a `deps: re-pin imbh X` PR: the binding's release
number tracks what it can express, and imbh had moved three releases ahead (`0.6.1`, `0.6.2`, `0.7.0`,
published 2026-08-09). The bump-only reading was raised and declined explicitly rather than assumed.

**The re-pin.** `imbh` / `imbh-core` / `imbh-lgtm` 0.6.0 → 0.7.0, in lockstep as always (the
`imbh-core` instance must unify, else `imbh::Attributes != imbh_core::Attributes` in the glue).
`cargo update -p imbh -p imbh-core -p imbh-lgtm` moved exactly the eight `imbh*` crates and nothing
else — no third-party crate shifted, so the DataFusion tree was untouched and the rebuild was cheap.
0.6.1/0.6.2 in between were the Docker log driver's `IMBH_LISTEN_ADDR=auto` address-family bug and
its packaging; neither reaches this binding.

**The 0.7.0 change that could have hurt, and why it didn't.** 0.7.0 moved imbh's canonical-JSON codec
onto `serde_json`, which is a *data-format break*: `Double(1.0)` now encodes as `1.0` where it encoded
as `1`, and extreme magnitudes take exponent form. This binding calls
`imbh_core::canonical_json_object` at three sites in `rust/src/lib.rs` — the label strings behind
`MetricSeries`, `VolumeBucket.Labels`, and the series/instant paths — so it is directly on the changed
path. It is a non-event here for a reason worth stating rather than discovering later: those pairs come
from a *label set*, and only string-valued attributes ever become labels upstream, so the encoder's
float branch is unreachable from them. The full `-race` suite passing unchanged is consistent with
that, not a coincidence to be relied on — a future surface that renders arbitrary `AnyValue` maps
(exemplar attributes are already Utf8 passthrough, so not that one) would sit on the changed branch.

**`MetricDimensions` — the 0.7.0 surface worth taking.** `OP_METRIC_DIMENSIONS = 34` →
`(*DB).MetricDimensions(ctx, metric) []MetricDimension{Name, Values}`, over
`Db::metrics().dimensions(metric)`. It is not a nicer `MetricSeries`; the two answer different
questions, and the difference is the point:

- It is **kind-agnostic**. PromQL cannot select a cumulative histogram bare — the buckets are reachable
  only through `histogram_quantile(…)` — so a caller building a group-by/filter picker cannot discover
  a histogram's axes by evaluating a selector, the way it can for a gauge or a sum. This unions the
  five metric tables by name and answers for a histogram exactly as for a gauge. That is why
  `TestMetricDimensionsHistogram` exists and is the load-bearing one of the three.
- It reports the promoted `service` column under the `service` key (the name PromQL evaluation gives
  it), whereas `MetricSeries` deliberately leaves the resource axis out.

**Wire shape: flat pairs, not a nested list.** imbh answers `Vec<(String, Vec<String>)>`; the batch is
two Utf8 columns `label`/`value`, one row per pair, and Go regroups by scanning runs of equal `label`.
Flattening is lossless *here specifically* because upstream only ever creates a key from a value it
observed, so a key with an empty value list cannot occur — worth checking again if that ever changes,
since the flat form has no way to say "this axis exists with no values". Regrouping by run rather than
by map also preserves upstream's sort, which a picker renders directly; the test asserts the sort and
the no-duplicate-name property precisely because the decoder depends on them.

**Closing the pre-tag version hole (TODO item, filed after `v0.5.0` died).** The known defect:
`release.yml`'s `Resolve version` step compares the pushed tag against `internal/release.Version`, but
can only fire *after* the push, which is already the point of no return — `proxy.golang.org` caches the
tag → commit mapping immutably whether or not the release succeeded. The TODO proposed a PR-side check.
**A PR-side check alone would not have caught `v0.5.0`, and noticing that changed the fix.** That tree
was perfectly self-consistent when it merged: constant `v0.3.0`, newest tag `v0.3.0`, nothing to flag.
The disagreement was introduced later and outside the tree entirely — by a human typing
`git tag v0.5.0` against it. No check *of the tree* can see that, because the wrong value never entered
the tree. So the fix is two guards on two different failure modes:

- `scripts/check-version.sh` (`make check-version`, run by `ci.yml`'s cheap no-Rust `lint` job on every
  push and PR, and by `make release`): the constant is semver; every version reference in
  `internal/release/release.go` and `cmd/imbhgo-fetch/main.go` and every `@vX.Y.Z` module-path pin in
  `README.md` agrees with it; and it is not *behind* the newest release tag. This catches the
  half-applied bump — the drift the previous two journal entries both had to chase by hand.
- `scripts/tag-release.sh` (`make tag`): takes **no version argument**. It reads the tag name from the
  constant, and additionally requires a clean tree, `main`, `HEAD == origin/main`, and that the tag
  exist neither locally nor on `origin`. A human who cannot type the version cannot mistype it. This is
  the guard that actually closes `v0.5.0`'s failure mode. Pushing stays a separate manual command —
  publication should remain a deliberate act.

Two implementation notes. The consistency scan compares on the `vX.Y.Z` **core**, because a version is
not the rightmost thing on these lines: `release.go` documents asset names like
`libimbhgo-v0.7.0-linux-amd64.a.zst`, whose `-linux-amd64` is indistinguishable from a semver
prerelease suffix to a regex — the first draft rejected the tree over its own doc comments. Each file
must also contain the exact version verbatim, so a bump that moved the cores but dropped a suffix still
fails. And the not-behind check treats *equality* as normal: `main` sits at the last release until the
next bump, so only strictly-behind is an error. `ci.yml`'s lint job needed `fetch-depth: 0` — a shallow
checkout carries no tags to compare against.

Both scripts were validated against a fixture repo under `.agents-workspace/tmp` rather than by
inspection: the `v0.5.0` death state (constant behind the tag), a half-applied bump with stale README
pins, stale doc examples in `release.go`, and the correct-bump case, plus `tag-release.sh` refusing a
dirty tree and refusing to re-create the existing `v0.6.0` tag. All four rejections and both refusals
fired; no tag was created.

**The bump.** `make release VERSION=v0.7.0` — `bump-version.sh` swept the three files (4 lines each),
`check-version.sh` then passed against the newest tag `v0.6.0`. `make release` now runs the version
check between the sweep and the build, so a bad sweep fails before the expensive part.

**Gate.** Full standard gate green on linux/amd64 with imbh 0.7.0: `cargo build --release`,
`cargo clippy --release -- -D warnings`, `cargo test` (no `#[test]` in `rust/`, as documented),
`gofmt -l` clean, `go build`, `go vet`, `go test -tags sable_extern_lib -race -count=1 ./...` (70 root
tests including the three leak / UAF gates, plus 13 in `cmd/imbhgo-fetch`), and the quickstart example.
Nothing in the existing suite moved.

**Docs swept for pin drift**, following the standing lesson from the two previous release entries —
grep the version rather than editing the block you remember. `grep -rn "0\.6\.0"` over
`*.go`/`*.md`/`*.toml`/`*.yml` separated the five *pin statements* that must move (`ARCHITECTURE.md`
×2, `.agents/docs/OVERVIEW.md`, `AGENTS.md`, `.agents/docs/PLAN.md` ×4) from the *historical*
references that must not (`admin.go`, three tests, and the README rows that say which imbh version
introduced a capability). `README.md`'s stale "46 tests" claim was corrected to the measured 70.

**Not committed or tagged.** The tree is prepared and green; committing, the release PR, and the tag
push remain the maintainer's, per the repo protocol.

## 2026-08-09 — the v0.7.0 PR's Windows failure was not the re-pin, and the thing under it was `Close()`

**The symptom.** `gate windows/amd64` failed on PR #12 (run 31300998292) at `go test -race`; every
other leg was green. The test itself passed all of its assertions in 0.42s. What failed was Go's
teardown:

```
--- FAIL: TestFlushPolicySealsOnItsOwnClock (0.42s)
    testing.go:1464: TempDir RemoveAll cleanup: unlinkat C:\...\001: The directory is not empty.
```

**Ruling out the re-pin first, because that is what the PR changed.** `crates/imbh-storage` — the WAL
/ segment / flush path — has *zero* changes between imbh v0.6.0 and v0.7.0, and the diff to
`crates/imbh/src/lib.rs` is entirely inside `mod tests` (two new test functions). The only production
code in the 0.6.0 → 0.7.0 window that reaches this binding is `imbh-core`'s canonical JSON and
`metrics.rs`'s new `dimensions`. Re-running the identical commit went green, confirming a race rather
than a regression. Worth keeping as a method: on a red CI leg, diff the *upstream* over the version
window before theorising, since "the thing I changed" is the cheapest hypothesis to falsify.

**What was actually wrong, and it long predates this PR.** `imbhgo_close(id)` was
`DBS.lock().unwrap().remove(&id)` and nothing more. That is not a close. `imbh::Db` has **no `Drop`
impl**, so dropping the last `Arc` runs none of what `Db::close()` exists to do: drain the
async-ingest worker, **join the background maintenance thread**, `seal()` a final time, and
`commit_pending()`. Two consequences, only one of which anyone could see:

- `Close()` on a durable database gave no guarantee the buffer had been sealed. Nothing was lost — the
  WAL replays at the next open — but the on-disk shape after a *clean* shutdown was whatever the last
  scheduled seal happened to leave.
- `Close()` returned while imbh's maintenance thread was still running. That thread holds the files it
  is mid-seal on, and on Windows an open handle blocks `unlink`, so a test removing its temp directory
  immediately after `Close()` loses the race. On Linux unlinking an open file is legal, so the same
  bug has no symptom — which is exactly why it survived this long, and a reminder that the Windows leg
  earns its 150-minute timeout by observing things the Linux legs *cannot*.

`TestFlushPolicySealsOnItsOwnClock` is the test that exposes it because it is the one running a
`tick=10ms` scheduler: the window in which the worker is mid-tick at `Close()` is widest there.

**The fix.** `imbhgo_close` now takes the handle out of the registry (releasing the map lock before
the slow part, so a seal cannot block every other op's `lookup_db`) and then runs
`db.blocking().close()`. Three things make blocking there correct rather than merely convenient:
`Db::blocking()` documents "do not call from inside an async runtime", and Go calls `imbhgo_close`
**straight through cgo** rather than from a sable handler, so we are on a Go-owned thread with no
ambient runtime; the join `close()` performs is of an *OS thread*, because `Maintenance::Background` is
the only variant this binding ever builds (`Maintenance::Runtime`, the `MaintHandle::Task` case, stays
deliberately unsupported), so there is no task to await on the runtime we are blocking; and `close()`
is idempotent, so a double `Close()` is safe — the second call finds no registry entry anyway.

The `Result` is dropped, because Go's `Close()` returns nothing. A failed final seal leaves the rows
in the WAL for the next open, the same state a crash would leave, which is how imbh itself treats a
`commit_pending` failure at close. Changing that means changing the Go signature; filed in `TODO.md`.

**Testing something whose symptom is invisible on the platform you develop on.** Neither property —
a joined thread, a released handle — is observable from Go, and the *failure* is only observable on
Windows. So `close_shutdown_test.go` asserts the one consequence that is portable and that only a real
close produces: with `Flush: "manual"` every automatic trigger is off, so if a reopen finds the rows
in **segments** rather than the buffer, `Close()` must have sealed them. `MaintenanceBackgroundNs` is
set to an hour — long enough that it cannot be what sealed, while still giving `close()` a thread to
join, so the join path is exercised rather than the trivial no-worker case. The gate was verified by
reverting the Rust change and rebuilding: it fails with `buffered=3 sealed=0` against the old
behaviour and passes with the fix. A regression test that has never been seen to fail is a guess.

**A risk that did not materialise.** `close()` now blocks on a final `seal()`, which takes the storage
write lock — so the worry was a deadlock against the leak gates, where `TestNoLeak` closes a cursor
without draining and then immediately closes the DB 150 times. It is fine: `rows.Close()` drops the
receiver, the handler's `tx.send` fails, and it breaks and drops its `Arc` before `close()` needs the
lock. Full suite green under `-race`, root package 5.1s → 6.8s for the 150 extra real closes.

**Gate.** `cargo build --release`, `cargo clippy --release -- -D warnings`, `gofmt -l` clean,
`go build`, `go vet`, `go test -tags sable_extern_lib -race -count=1 ./...` (72 root tests now,
including the three leak / UAF gates and the two new close gates), the quickstart example, and
`scripts/check-version.sh`.

## 2026-08-09 — `Close() error`: the reporting half of the close fix, taken as a v0.x signature break

Follow-on to the entry above, which made `imbhgo_close` run imbh's real `Db::close()` but dropped its
`Result` because `func (db *DB) Close()` had nowhere to put one. That was the last open item on the
close work, and the user's call was explicit: compatibility breaks are acceptable during v0.x.

**Signature change, not a second method.** The alternative was a `CloseErr()`/`Shutdown() error` twin
alongside the silent `Close()`. Rejected: the silent spelling is the one every caller already types
and every example already shows, so a twin leaves the default path silent forever and the API carrying
two names for one operation. `Close() error` makes the reporting path the default and the discarding
path explicit — and, usefully for a break, `defer db.Close()` still compiles, so **not one call site in
this repo needed touching** (13 test files, the README, the quickstart). The break is real but it only
bites code that vets for unchecked errors.

**The ABI grew an `err_id`, reusing the open path's convention.** `imbhgo_close(id, err_id) -> u64`:
`1` for a clean shutdown, `0` with the cause stashed under `err_id` in the same `QUERY_ERRORS` slot map
the opens use and Go fetches through `OP_QUERY_ERROR`. A direct C call has only a `u64` return, so this
is the same out-of-band shape `imbhgo_open*` already needed for exactly the same reason. The helper was
therefore renamed `store_open_error` → `store_direct_error` and its doc generalized, because it now
states a convention that spans entry points rather than a fact about opening: **`0` is the failure
return** — a handle id for the opens, a success flag for the close.

**The handle is released even when the shutdown errors.** `imbhgo_close` removes the registry entry
*before* closing (it already did, to keep the seal off the map lock), and that ordering is now a
documented API property rather than an implementation detail: an errored shutdown is still a shutdown,
there is no half-open state to retry against, and a caller must not be left holding a live id it cannot
free. So Close is not retryable and a second call is a no-op returning nil — an unknown id reports
success, which is also what keeps `TestCloseIsIdempotent` honest (a doubled Close must not invent an
error).

**What an error means, and the test says so.** A failed final seal is a reporting matter, not data
loss: the rows stay in the WAL and replay on the next open, the state a crash leaves, and how imbh
itself treats a `commit_pending` failure at close. `TestCloseReportsShutdownError` asserts both halves
— the error surfaces *and* a reopen finds the rows — so the doc contract on `Close` is executable
rather than a claim in a comment.

**Injecting the failure.** Borrowed from imbh's own `failed_seal_restores_buffer`: write a regular file
where the `logs/` partition directory has to be created, and the segment write's `create_dir_all`
fails. Preferred over the obvious chmod-the-directory trick because it is deterministic, behaves the
same for root (chmod is a no-op there, so that test would silently stop testing anything in a container
running as root), and works identically on Windows — where the release matrix now has a real gate. It
fails the *seal*, which `Db::close()` propagates with `?` (unlike `commit_pending`, whose failure imbh
deliberately swallows), and the message that reaches Go is the real one: `imbhgo: close database:
storage error: I/O error: Not a directory (os error 20)`. The test also checks `liveDBs()` drops by one
across the failed close and that `pendingQueryErrors()` drains to 0, so neither the handle nor the
cause slot leaks on the error path.

**Gate.** `cargo build --release`, `cargo clippy --release -- -D warnings` clean, `gofmt -l` clean,
`go build`, `go vet`, `go test -tags sable_extern_lib -race -count=1 ./...` green (73 root tests, one
more than before), the quickstart example, and `scripts/check-version.sh`. Docs updated in step:
`ARCHITECTURE.md`'s registry paragraph (the `Result` is no longer dropped), the README's ingest /
lifecycle prose, its coverage matrix (a `close` row), and a new **API stability** bullet under
Limitations recording the break for v0.x consumers. `internal/release.Version` is untouched — tagging
is a deliberate, separate act.

## 2026-08-09 — v0.8.0 prep: the imbh 0.8.0 re-pin, and the two settings that became database state

Re-pinned `imbh`/`imbh-core`/`imbh-lgtm` `0.7.0 -> 0.8.0` in lockstep (so the `imbh-core` instance
still unifies) and added `imbh-attrstats 0.8.0` alongside them, with imbh's off-by-default `attrstats`
feature switched on. The lockfile moved for exactly those nine crates and nothing else — the first
`cargo update` run swept the whole graph (DataFusion 54.0→54.1, forty-odd third-party bumps) and was
thrown away in favour of letting `cargo build` do the minimal resolution the manifest edit forces.
A release diff that also carries an unrelated forty-crate bump is a release whose regressions have two
possible causes.

**The change with teeth is that the promoted key set and the retention policy became durable database
state.** Both used to be per-handle configuration; they now live in `db.info` and are read at open, so
*omitting* `DbBuilder::promote` / `::retention` **inherits** what the database carries instead of
resetting it to empty / keep-everything. `build_db` already called each setter only when the caller had
spelled one, so the binding inherited the new reading for free — and that is the right reading of "leave
it alone", since the failure it ends is silent: a writer opened with `promote(["k"])` and a reader opened
without it disagreed about the column layout of the very same segments, and a housekeeper process
applying retention had to invent a policy from its own flags. What the change *costs* is the ability to
say "clear it": an omitted field can no longer mean empty. Hence `DbOptions.ResetPromote` /
`ResetRetention`, which send an explicitly empty policy — the only spelling that still demotes. Both are
new fields rather than a reshaped `DbOptions`, so no existing caller is touched.

**Three glue edits were forced, and one of them was a wrong answer this binding had been returning.**
`Db::segment_files` became fallible, because it now reads a fresh on-disk snapshot on a read-only
handle. It used to read the reader's in-RAM segment lists, which `open_read_only` deliberately leaves
empty — so `(*DB).SegmentFiles` returned `[]` for a fully populated database, and `[]` is
indistinguishable from "this table has no segments". Nothing errored; a host handing the paths to DuckDB
just got no data. `TestSegmentFilesOnReader` is the gate. The other two are additive counters:
`CompactionReport.segments_converged` (a 1→1 rewrite of a segment whose schema lags the promote set,
counted apart so `segments_merged` stays literally true) and `MaintenanceReport.pending_*` (a
maintenance pass now commits an external preparer's records before retention).

**Surfaced, in the order they compose.** `AttributeStats` measures — cardinality, sigma, the
cardinality curve over a window ladder, and both verdicts — `SetPromoted` acts, and `CompactBounded`
converges the segments the act left behind. Alongside them `Promoted`, `Retention`, `CommitPending`, and
`CompactionReport.SegmentsConverged`. New ops 35–40; nothing needed the C ABI, since all of it fits the
`[db id][JSON]` byte-`Call` shape.

**`OP_ATTRIBUTE_STATS` is the one op that does not mirror its reply field-by-field**, and the exception
is deliberate. Mirroring buys compile-time breakage when an upstream field moves, which is why every
other `*Wire` struct does it; the report is ~40 fields across five nested types whose entire purpose is
to be read as data by something that did not derive it, and upstream ships the `Serialize` derives for
exactly that (`imbh-attrstats/serde`, which imbh's `serde` feature forwards — so enabling `attrstats`
needed no second feature switch). What crosses is upstream's own JSON, wrapped with the promote and
index verdicts computed by upstream's own `promote_verdict` / `index_scale`: a threshold copied to the
Go side of an FFI boundary is a threshold that drifts. `TestAttributeStats` reads every field the Go
mirror declares, so a rename upstream fails a test instead of decoding to a zero value.

**One existing test changed its expected answer, and it was pinning a bug.**
`TestCompactionAcrossAPromotedKeyChange/promote_a_key_between_seals` asserted that after promoting
`tenant` between two seals, `CountLogs(tenant=acme)` returned **0** on the rows sealed before the
promotion — and the comment justified it as answer-preserving, which was true of compaction and false of
the answer. imbh 0.8.0 compiles a promoted key to `CASE WHEN "k" IS NOT NULL THEN "k" ELSE
json_get_str(attributes, $k) END`, so the predicate reads the key out of the JSON blob on exactly those
rows; the count is now 2. Every host that edited its promote list between runs had been losing history
to a query that returned a smaller number rather than an error. The case now asserts 2 and says why.
Compaction reinforces it from the other side: a merged segment derives the missing column from the
retained JSON instead of null-filling it, so the fallback stops being permanent for rows it rewrites.

**Gate.** `cargo build --release`, `cargo clippy --release -- -D warnings` clean, `cargo test`,
`gofmt -l` clean, `go build`, `go vet`, `go test -tags sable_extern_lib -race -count=1 ./...` green (83
root tests, ten more than before, including the three leak/UAF gates; 13 in `cmd/imbhgo-fetch`), the
quickstart example, and `scripts/check-version.sh`. Docs swept in step: the five upstream-pin statements
(`AGENTS.md`, `ARCHITECTURE.md` ×2, `OVERVIEW.md`, `PLAN.md`), `ARCHITECTURE.md`'s op table (rows 35–40)
and source map (`attrstats.go`), the README's coverage matrix and test count, and `internal/release`
bumped to `v0.8.0` via `scripts/bump-version.sh`.
