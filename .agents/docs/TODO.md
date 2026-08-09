# Project To-Dos

Follow-ups for the imbh-go binding. Each item should be resolved or removed once addressed. The
completed-and-verified milestones (M0–M4, the full LGTM surface, the leak gates) live in `JOURNAL.md`
and are not repeated here.

## Fillable coverage gaps

Missing capabilities that map to a real IMBH facade method and would slot into the existing zero-copy
stream / byte-`Call` machinery. Sourced from the 2026-07-24 feature-coverage matrix. Each notes the
upstream entry point and the wiring pattern.

### High value (SQL can't cleanly substitute)

- [x] **`LogPage` cursor paging.** ✅ 2026-07-24. `logpage.go`: `QueryLogPage(LogQuery, Cursor) *LogPage`
      + `LogPage{Entries,Next,Stats}`, opaque `Cursor`, `QueryStats`. `OP_LOG_PAGE=31` streams the page
      rows zero-copy via `query_batches_with_stats`; the `{next,stats}` (known only post-drain — schema
      metadata was ruled out) ride back through `OP_LOG_PAGE_META=32`, a byte-`Call` keyed by query id
      mirroring `OP_QUERY_ERROR`. Cursor carried opaquely (Go never inspects it → future-proof vs the
      keyset-paging switch the imbh docs flag); `after` round-trips through imbh's serde `PageCursor`
      (enabled imbh `serde` feature, pulls no new crate). **Also delivered `QueryStats`** (the same
      side-channel). Offset-cursor derivation mirrors `LogsApi::query`; revisit on a keyset move.
      *(imbh: `logs().query`, `LogQuery::after`, `query_batches_with_stats`)*
- [x] **Assembled `Trace` tree.** ✅ 2026-07-24. `trace_tree.go`: `TraceNode{Span; Children}` +
      `AssembleTrace([]Span) []*TraceNode` (parent→child forest; orphans surface as roots, dup SpanID
      first-wins, deterministic StartTime/SpanID ordering) + `(*DB).GetTraceForest(traceID)` (`GetTrace`
      was taken). Pure Go, 4 tests. *(binding-only)*
- [x] **Trace→log correlation drill-down.** ✅ 2026-07-24. Added `TraceID`/`SpanID` to Go `LogQuery` →
      `build_log_query` uses `imbh::TraceId::from_hex`/`SpanId::from_hex` → `.trace_id()`/`.span_id()`.
      Landed together with the predicate fields below. *(imbh: `LogQuery::trace_id`/`span_id`)*

### Richer typed-query fields (map to existing builders)

- [x] **`LogQuery` predicates.** ✅ 2026-07-24. Added `SeverityAtLeast` (→ `SeverityNumber(u8)`),
      `AttrExists`, `AttrMatches`, `AttrIn`/`AttrNotIn`, `AttrGt`/`Ge`/`Lt`/`Le`, `AttrRegex` to the Go
      struct + `LogQueryWire` + `build_log_query`. `TestLogQueryTraceCorrelationAndPredicates` covers
      trace-id, severity, and attr-exists filtering. *(imbh: `LogQuery` builder)*
- [x] **`LogQuery` arrival axis.** ✅ 2026-08-07, with the imbh 0.6.0 re-pin. `ObservedAfter` (strict
      `observed_time > t`) + `OrderBy` (`LogOrderTime`/`LogOrderObservedTime`) on the Go struct +
      `LogQueryWire` + `build_log_query`, which became fallible so an unknown axis is rejected on all
      four surfaces sharing the wire instead of silently defaulting to event time; `LogEntry.ObservedTime`
      decodes the arrival clock. Makes a correct tailer expressible (event time is not monotone in
      arrival). `observed_time_test.go`. *(imbh: `LogQuery::observed_after`/`order_by`, `LogOrder`)*
- [x] **`traces().search` (`TraceSummary`).** ✅ 2026-07-24. `OP_TRACE_SEARCH=21` →
      `SearchTraces(TraceQuery) []TraceSummary`. `TraceQuery` wire covers service/name/status/kind/
      min-max duration/attr_eq/start-end/limit; `TraceSummary`→Arrow mapped binding-side (no upstream
      `search_batches` needed — the earlier "blocked" note was wrong). `traces_search.go`;
      `boolAt` reader added to `results.go`. Richer attr predicates (exists/matches/in/not_in/numeric/
      regex) ✅ added 2026-07-24 (LogQuery parity) — `TraceQuery` now has the full `Attr*` set.
      *(imbh: `traces().search`)*
- [x] **`metrics().instant` (`Vector`).** ✅ 2026-07-24. `OP_METRIC_INSTANT=22` →
      `QueryMetricInstant(MetricQuery) []InstantSample{Labels,Time,Value}` (one sample per series = last
      point of the range). Reuses `MetricQueryWire`/`build_metric_query`; `Vector`→Arrow via the shared
      `series_batch` helper. *(imbh: `metrics().instant`)*

### Discovery / catalog (small, flat-table shaped)

- [x] **`attrs()` discovery** ✅ 2026-07-24. `discovery.go`: `(*DB).AttrNames()` / `AttrValues(key)` via
      new ops `OP_ATTR_NAMES=15` / `OP_ATTR_VALUES=16` → `attrs().names()` / `values(&key)` → single Utf8
      Arrow column, decoded to `[]string`. *(the API is `pub async fn` — the earlier `pub fn` grep missed it.)*
- [x] **`metrics().catalog` / `series` / `exemplars`.** ✅ 2026-07-24. `OP_METRIC_CATALOG=17` →
      `MetricCatalog() []MetricInfo{Metric,Unit,Temporality,Kind}`; `OP_METRIC_SERIES=18` →
      `MetricSeries(metric) []string` (canonical JSON label-set via `imbh_core::canonical_json_object`,
      added `imbh-core` path dep to `rust/Cargo.toml`); `OP_METRIC_EXEMPLARS=19` →
      `MetricExemplars(metric) []Exemplar{Time,Value,TraceID,SpanID,Attributes}` (ids via `to_hex()`,
      SQL-NULL when absent). *(imbh: `metrics().catalog`/`series`/`exemplars`)*
- [x] **`logs().volume` / `volume_by`.** ✅ 2026-07-24. `OP_LOG_VOLUME=20` → `LogVolume(q, stepNs)` /
      `LogVolumeBy(q, stepNs, groupBy)` → `[]VolumeBucket{Time,Labels,Count}` over `logs().volume_by`
      (reuses `build_log_query` for the filter; labels canonical JSON). *(imbh: `logs().volume`)*

### Admin / lifecycle surface

- [x] **Read-only open** (`Db::open_read_only`) ✅ 2026-07-24. `admin.go`: `OpenReadOnly(path)` →
      new FFI `imbhgo_open_read_only` (mirrors `imbhgo_open`). Takes no writer lock, coexists with the
      single writer + other readers; writes on the handle are rejected (tested). *(imbh: `open_read_only`)*
- [x] **`DbBuilder` options** ✅ 2026-07-24. `admin.go`: `OpenWith(DbOptions)` → new FFI
      `imbhgo_open_opts` (JSON options → `DbBuilder` setters in `build_db`). Exposes read-only,
      allow-stale-reads, memory budget, compression (+zstd level), WAL mode (+interval), retention
      (days/max-disk), refresh (+ttl), background maintenance, promote keys. The two host-runtime-Handle
      variants (`Maintenance::Runtime`, `Ingest::Async`) are intentionally deferred — they need explicit
      tokio-runtime wiring. *(imbh: `DbBuilder`)*
- [x] **Ops passthrough** ✅ 2026-07-24. `ops.go`: byte-`Call` ops `OP_STATS=23`..`OP_EXPORT=30` →
      `Stats`/`Maintain`/`Compact`/`Snapshot`/`Segments`/`SegmentFiles`/`DurableThrough`/`Export`
      (+ `ExportRecords`, Arrow-IPC decode). Request `[db id][JSON args]`; reply JSON of a serde wire
      struct (imbh's return structs derive no serde, so each is mirrored field-by-field), or raw
      Arrow-IPC bytes for export. `Table` string type (7 variants). *(imbh: `Db` methods)*

## Robustness / packaging (not coverage — see JOURNAL "remaining")

- [x] On-disk durability test ✅ 2026-07-24. `durability_test.go` / `TestDurabilityReopen`:
      `Open(TempDir)` → ingest logs+gauge → `Flush()` (seal; required for cross-reopen persistence) →
      verify → `Close()` → re-`Open(same path)` → query without re-ingest, assert counts/values survive.
- [x] Concurrency-under-load test ✅ 2026-07-24. `concurrency_test.go` / `TestConcurrentQueries`:
      48 goroutines × 60 iters, mixed SQL + typed queries against one shared `Db`, every `Rows` drained
      + closed. **Surfaced a real sable FFI memory-safety bug** (empty-result pointer `0x1` from
      `Vec::as_ptr` rejected by Go's GC on stack scan; hit via `Rows` teardown's `fetchQueryError`).
      Fixed in `../sable` (null-for-empty in `sable_call_result`; non-scanned `uintptr` in
      `call.go::callResultBytes`). See JOURNAL 2026-07-24.
- [~] External consumability: **deps done** ✅ 2026-07-24 — no local path deps remain.
      - **imbh** consumed from crates.io `0.1.1`: `imbh`/`imbh-core`/`imbh-lgtm` pinned in lockstep so the
        `imbh-core` instance unifies.
      - **sable** pinned as a git dep at the **`main`** commit `0c6fe56` (carries the memory-safety fix
        from PR #1 and the Apple-target port from PR #2): Rust
        `sable = { git = "https://github.com/moriyoshi/sable", rev = "0c6fe56" }` (cargo finds the crate in
        the repo's `rust/` subdir), Go a **direct** `require github.com/moriyoshi/sable
        v0.0.0-20260726045720-0c6fe56eb099` with **no `replace`** (a replace is ignored for downstream
        consumers, so a direct require is what actually makes it externally buildable). Full gate green
        incl. the concurrency crash-catcher under `GOGC=10 -race`.
      - **Still open (infra):** CI + an amd64 run. **Follow-up:** the pin is still a fix-branch commit, not
        `main` — merge it and re-pin to a `main` commit/tag for durability. That merge needs a **signed**
        commit: sable's `main` ruleset requires verified signatures and the key is passphrase-protected
        (feature branches are exempt, which is why the branch push works unattended).
- [x] Upstream Arrow-native `imbh-lgtm` execute path — **DONE upstream AND adopted here** ✅ 2026-07-24.
      The three LGTM handlers (`promql`/`logql`-range/`traceql`) now call `execute_promql_batches` /
      `execute_logql_batches` / `execute_traceql_batches` and stream the upstream batch directly — dropped
      our manual `Vec<PromSeries>`→Arrow remap and `labels_json`. New schema is `labels:Map<Utf8View,Utf8View>`,
      `ts:Timestamp(ns)`, `value:Float64` for series and `{trace_id:Utf8View, span_ids:List<Utf8View>}` for
      traces; Go `decodeLabeledSeries`/`decodeTraceMatches` rewritten to read Map/List/StringView/Timestamp
      (new `mapStringAt`/`stringListAt`/`stringFromArray` readers). **Go-facing `Series`/`Point`/`TraceMatch`
      unchanged** — `lgtm_test.go` passed unmodified (behavior-preservation proof). arrow-go v18.5.1 imports
      Map/List/StringView/Timestamp over the C Data Interface cleanly; leak/UAF gates green ×3 under -race.
      `metric_instant` intentionally stays on the old `series_batch` schema (its own decoder).
      *(imbh-lgtm: `execute_*_batches`)*

## Watch-items / deferred (extracted by good-sleep 2026-07-25)

Not "just wire it" gaps — these are open follow-ups and revisit triggers surfaced across the JOURNAL
entries, now consolidated into `.agents/docs/LTM/`. Cross-referenced to the LTM doc that carries the detail.

### Infra (the only remaining non-code work — needs user decisions)

- [x] **Validate `release.yml` end-to-end on real runners.** ✅ 2026-07-26 — run 30185313898 completed
      `success`. All six real cells built, `publish` attached 6 assets + per-asset `.sha256` + a combined
      `SHA256SUMS` to `v0.1.0`, and **both `smoke` jobs passed**, proving a consumer can `go get` the module,
      `imbhgo-fetch` the prebuilt archive, and build + run with **no Rust toolchain**. Everything downstream
      of `Install zig` is now exercised. *(2026-07-26 "CD round 4" entry)*
- [~] **CI + an amd64 run.** Workflow landed 2026-07-28: `.github/workflows/ci.yml` runs on push to `main`,
      on every PR, and on `workflow_dispatch`. Three jobs — `lint` (no Rust: `gofmt`, vet/test of the
      cgo-free `cmd/...` + `internal/...`, and a cross-compile of `imbhgo-fetch` for all five published
      cells, so a formatting or pure-Go break reports in ~1 min), `gate` (matrix `linux/{amd64,arm64}`:
      `cargo build --release` → `go build` → `go vet` → `go test -race` → the quickstart example →
      `cargo clippy -D warnings`, with `if: ${{ !cancelled() }}` from `go vet` on so one failure does not
      mask the rest), and `apple-check`. Every step was dry-run locally first and is green. **Still open:**
      the first real-runner run — the same "validate end-to-end" bar `release.yml` had to clear. Watch for
      runner disk (the host `target/` here is 6.8 GB) and cold-build wall clock (`timeout-minutes: 120`).
      Caching is `Swatinem/rust-cache` with `save-if` restricted to `main`, so PRs restore but never evict.
      *(LTM: build-toolchain-and-deps)*
- [~] **`windows/amd64` — now builds; promote out of best-effort once it is link-tested.** Unblocked
      upstream 2026-07-26: sable landed the Windows fast crossing (its PR #7) and IOCP fd-fusion (#10), and
      now tests the **fast** staticlib for `x86_64-pc-windows-gnu` natively. Re-pinned here, the cell was
      reproduced green locally — a 340 MB archive of 2732 `Intel amd64 COFF` members exporting
      `imbhgo_open` / `imbhgo_shell_free` / `sable_goexec_init` / `sable_call_result`. Left `best_effort:
      true` deliberately: that flag gates only *failure*, so a green build already uploads and publishes,
      and nothing yet link-tests or runs the archive on Windows (`smoke` covers only linux/{amd64,arm64},
      and `link_windows.go`'s lib set is an unverified guess that must union with sable's — sable adds
      `-lkernel32` and `-ldbghelp` that ours omits). **Promote to a blocking cell once a windows `smoke`
      job exists**; until then a real regression there would pass unnoticed.
      *(2026-07-26 "CD round 5" entry)*
      **The predicted regression arrived 2026-07-28**, and not at link time: a downstream consumer's
      windows/amd64 release leg failed *before* the compiler, because `imbhgo-fetch -print-env` chose its
      shell dialect from the **target** GOOS and emitted cmd.exe's `set VAR=…` into git-bash. Fixed on main
      (`-shell sh|cmd|powershell`, POSIX default) — **but the fix is unreleased**, and consumers pin
      `imbhgo-fetch@v0.1.0`, so this needs a `v0.1.1` tag to reach anyone. A windows `smoke` job that runs
      the documented `eval "$(… -print-env)"` under the Actions `bash` shell would have caught it.
      **A native windows gate landed 2026-07-28** as `gate-windows` in `ci.yml`, following sable's own
      `verify-windows` recipe: build for `x86_64-pc-windows-gnu` on a `windows-latest` runner (gnu ABI,
      because Go's cgo on Windows links with mingw gcc, not MSVC), hand the archive to cgo via
      `CGO_LDFLAGS="-L$(pwd -W)/…"` — the documented consumer form, so `link_windows.go`'s `-limbhgo` and
      Win32 lib set are exercised rather than bypassed — then `go build` (the link gate) → `go vet` →
      `go test`. Note the "must union with sable's" worry is **already handled by sable**: under
      `-tags sable_extern_lib` its `link_extern.go` contributes `-lkernel32 -lntdll -luserenv -lws2_32
      -ldbghelp`, so the union is complete at the cgo level; what was never proven is that a real mingw
      `ld` resolves the combined set, which is what this job settles. `-race` is `continue-on-error` for
      now (sable reports the detector unavailable on the fused Windows path — this measures whether that
      also holds here instead of assuming it). **Remaining:** promote the release-matrix cell out of
      `best_effort: true` once this job is green, and add the windows `smoke` job for the `-print-env`
      consumer flow, which this gate does *not* cover (it builds from source, never fetches an asset).
      *(2026-07-28 journal entry)*
      **First results, and the gate immediately earned its keep.** The link works: `go build` and `go vet`
      pass on Windows, so `link_windows.go` + sable's `link_extern.go` do resolve against the 340 MB COFF
      archive under a real mingw `ld`. `-race` also works there — its `continue-on-error` "success" was
      masking a run that failed identically to the plain one, with no race report — so **promote `-race`
      to the hard step and drop the plain run** once the suite passes. What fails is only the **on-disk**
      path, and it is **upstream**: `imbh-storage`'s `fsync_dir` (`wal.rs:315`) opens the DB directory as a
      file, a Unix-only durability idiom that returns `Access is denied. (os error 5)` on Windows, so every
      durable open dies at first-segment creation (`wal.rs:357`). Filed as
      **[moriyoshi/imbh#3](https://github.com/moriyoshi/imbh/issues/3)** with the `#[cfg(windows)]` no-op
      fix. **Fixed and re-pinned the same day**: imbh `ba448cd` took the no-op at *both* fsync sites (the
      WAL's and a second one in the Parquet/manifest write path that this report had missed), published as
      `0.1.1`; issue closed. No test skip was ever added — re-pinned to `0.1.1` instead (caret ranges meant
      a `cargo update`, though the declared versions and every doc naming `0.1.0` were bumped too), and
      `-race` was promoted to the hard step on the Windows leg at the same time. Local gate green against
      the new pin. **The windows `smoke` job landed the same day** in `release.yml`: a
      `windows-latest` cell in the existing smoke matrix, running the documented
      `eval "$(imbhgo-fetch -print-env)"` under Actions' `bash` (which on a windows runner *is* git-bash —
      the exact shell the `set VAR=…` regression was invisible in), then asserting `CGO_LDFLAGS` is
      non-empty rather than letting an empty one surface as a link error three steps later. The smoke
      program now also opens a **durable** DB, not just an in-memory one: in-memory is precisely the
      subset that kept working on Windows while imbh#3 broke every on-disk open, so the old program would
      have published that release green. Validated by extracting the step body verbatim and running it on
      Linux against the published `v0.1.1` asset. **Remaining:** it has never run on a real tag (the next
      release is its first), and the release-matrix cell still carries `best_effort: true` — now a
      deliberate one-line follow-up rather than a missing prerequisite. Note the interaction: while that
      flag stays, a failed windows *build* lets `publish` proceed without the asset, and this smoke job
      then fails on the missing download — louder than today's silence, but fail-fast at build is better.
- [ ] **Add `workflow_dispatch` to `release.yml`.** The `Resolve version` step already has a
      `github.event.inputs.version` branch, but the workflow declares only the `push`/`v*` trigger — so that
      branch is dead code and every re-validation costs a tag delete + re-push. Declaring the trigger makes the
      dead branch live and the release path cheap to iterate on. *(2026-07-25 "CD fix round 2" entry)*
- [x] **Catch a tag/`Version` disagreement before the tag is pushed.** ✅ 2026-08-09, with the v0.7.0
      prep — and the first candidate fix turned out to be only half of it. `release.yml`'s `Resolve version`
      step compares `GITHUB_REF_NAME` against `internal/release.Version` and fails the build — correct, but it
      can only fire *after* a tag push, which is already the point of no return: `proxy.golang.org` caches the
      tag → commit mapping immutably whether or not the release succeeded, so the tag cannot be moved and the
      version is burned. This is exactly how `v0.5.0` died (run 30967137791; recovered as `v0.5.1`).
      Landed as two guards, because a PR-side check alone would *not* have caught `v0.5.0`: that tree was
      self-consistent at merge (constant `v0.3.0`, newest tag `v0.3.0`) and only the human's later
      `git tag v0.5.0` disagreed with it. (a) `scripts/check-version.sh`, run by `ci.yml`'s cheap `lint`
      job on every push and PR (and by `make release`): the constant must be semver, every version
      reference in `internal/release/release.go` and `cmd/imbhgo-fetch/main.go` and every `@vX.Y.Z`
      module-path pin in `README.md` must agree with it, and it must not be *behind* the newest release
      tag. (b) `scripts/tag-release.sh` / `make tag`, which reads the tag name **from the constant** and
      takes no version argument, additionally requiring a clean tree, `main`, `HEAD == origin/main`, and
      that the tag exist neither locally nor on the remote. A human who cannot type the version cannot
      mistype it. `resolveVersion()` is untouched — the constant stays the source of truth. Pushing the
      tag is still deliberate and manual. *(2026-08-07 journal entry; closed by the 2026-08-09 entry)*
- [x] **Pin sable to a `main` commit.** ✅ 2026-07-26 — **closed, and it was two stale items, not one.**
      (a) `545d04f` had been on `main` since sable PR #1 merged 2026-07-24 (`bff774f`); the "on a fix branch,
      not `main`" wording had gone stale and was copied across the docs unchecked. (b) The macOS port
      (sable PR #2) merged 2026-07-25; its head was signed and extended upstream before landing, so the
      `62f3f34` this repo pinned became an orphan on no branch. Pinned to `main` thereafter (briefly
      `30b2c30`, then `0c6fe56` once the Windows work landed) — see the "current pin" line above, which is
      the single place to read it from. Full gate re-run green at each step. Verify such claims with
      `gh api repos/moriyoshi/sable/compare/main...<rev>` rather than trusting prose.
      *(LTM: build-toolchain-and-deps, sable-ffi-integration)*
- [~] **Wire an Apple `cargo check` into imbh-go's own CI.** Wired 2026-07-28 as the `apple-check` job in
      `ci.yml` (both Apple triples), pending its first real-runner run. **The premise of this item was
      wrong and the fix is worth remembering:** "a plain Linux job works because check never links" ignores
      that `cargo check` still **runs build scripts**, and the C dependencies do compile. Measured here:
      `cargo check --release --target x86_64-apple-darwin` on this Linux box fails in cc-rs building
      `zstd-sys` — `cc: error: unrecognized command-line option '-arch'` — because cc-rs emits Apple flags
      (`-arch x86_64`, `-mmacosx-version-min=10.7`) to the host gcc. It would need the zig-cc shim treatment
      `scripts/build-release.sh` gives the cross cells. The job therefore runs on a `macos-14` runner, where
      both triples compile natively with Xcode's clang and no cross setup at all (public repo, so the runner
      is free). Real-hardware certification (`GOOS=darwin make abi-check`) stays an upstream concern.
      *(2026-07-25 "CD fix round 3" entry; corrected 2026-07-28)*

### Deferred designs / revisit triggers

- [ ] **LogPage keyset-paging revisit.** The offset-cursor derivation (`prev_offset + rows_returned`,
      full-page-iff-`rows==limit`) is replicated in the glue, mirroring `LogsApi::query`. An upstream move to
      keyset paging invalidates it (and the `after` `as_u64` read) — revisit then. The Go `Cursor` is opaque
      raw JSON, so only that one glue line breaks, not the Go API. *(LTM: streaming-query-errors-cancellation)*
- [ ] **Host-runtime-`Handle` DbBuilder variants.** `Maintenance::Runtime` and `Ingest::Async` are intentionally
      deferred in `OpenWith(DbOptions)` — they need explicit tokio-runtime wiring, a separate design.
      *(LTM: imbh-upstream-surface)*
- [ ] **`FlushGauges` not surfaced.** imbh 0.2.0 added `Storage::flush_gauges` (buffered bytes/rows + the idle
      clock) alongside the flush scheduler, re-exported from the facade. `DbStats` already carries
      `BufferBytes`/`BufferRows`, so the only genuinely new signal is the idle clock — which matters to a host
      running its own scheduler rather than `DbOptions.Flush`. Surface it if such a host appears.
      *(JOURNAL 2026-08-01)*
- [ ] **PromQL metric-name sanitization.** Resolution is 1:1 + dots→underscores only, not full Prometheus name
      sanitization — a known follow-on if broader Prometheus name compatibility is wanted.
      *(LTM: lgtm-query-languages)*
- [ ] **Out-of-process housekeeping: only the commit half is surfaced.** `CommitPending` (imbh 0.8.0,
      v0.8.0 here) applies records an external preparer left behind, and `Maintain` now does it on every
      pass. The *prepare* half (`prepare_pending` — read the segments, write the rewrite, leave a record)
      lives behind imbh's `imbh-housekeeper` binary and its `housekeeping` feature, not the facade, so a
      Go host today runs that binary out of process or compacts in process. Surface it if a host wants to
      prepare from Go — it needs the feature switched on and a design for where the work runs, since the
      point of the split is that it is *not* on the writer. *(JOURNAL 2026-08-09, v0.8.0 prep)*
- [ ] **`AttributeStats` returns data, not a rendering.** imbh ships `imbh_attrstats::text::render` (the
      human-readable table its CLI and TUI print); the binding surfaces only the report and the two
      verdicts, so a Go caller formats its own. Worth mirroring only if a consumer asks — the report is
      the contract, and a text table is the thing most likely to drift without anyone noticing.
      *(JOURNAL 2026-08-09, v0.8.0 prep)*
- [ ] **`DbOptions.PromoteKeys` / `RetentionDays` changed meaning in v0.8.0** — omitted now *inherits*
      the database's durable setting rather than resetting it, per imbh 0.8.0. `ResetPromote` /
      `ResetRetention` are the explicit clears. This is a behavior break with no compile error attached
      for a consumer that relied on "unset means empty", so it is called out in the README's coverage
      matrix and the release notes; watch for a consumer report, since nothing can detect it for them.
      *(JOURNAL 2026-08-09, v0.8.0 prep)*
- [ ] **Pending ASAN/LSan leak gate.** A sanitizer-based third leak check is still on the wishlist (the counter
      + Valgrind gates cover shell + buffer today). Design new FFI tests so they can also run under a sanitizer.
      *(LTM: leak-uaf-verification)*
- [x] **Surface a close error from `(*DB).Close()`.** ✅ 2026-08-09. Taken as the **breaking signature
      change**, not a second method: `func (db *DB) Close() error`, since a `CloseErr`/`Shutdown` twin would
      leave the silent spelling as the one every caller already types. The ABI grew to
      `imbhgo_close(id, err_id) -> u64` — `1` clean, `0` failed with the cause in the same
      `QUERY_ERRORS` slot the opens use (`store_open_error` renamed `store_direct_error`, since it is now
      the shared convention for direct C calls: **`0` is the failure return**). The handle leaves the
      registry either way, so Close is not retryable and a second call is a no-op returning nil.
      `defer db.Close()` still compiles unchanged, which is why no call site needed touching.
      `TestCloseReportsShutdownError` injects the failure the way imbh's own `failed_seal_restores_buffer`
      does — a regular file where the `logs/` partition dir must be created — so it is deterministic,
      root-safe, and portable, and it also asserts the non-durability claim (reopen replays the un-sealed
      rows) plus handle release and slot drain. *(2026-08-09 entries)*
- [~] **Confirm darwin/windows prebuilt link libs.** The sable half is **done upstream** ✅ 2026-07-26:
      `link_extern.go` on `main` is now GOOS-gated (`#cgo linux: -lgcc_s -lutil -lrt -lpthread -lm -ldl`,
      `#cgo darwin: -liconv`, `#cgo windows: -lkernel32 -lntdll -luserenv -lws2_32 -ldbghelp`) instead of
      emitting the Linux set unconditionally, and this repo is re-pinned to it. **Still open:** our own
      `link_darwin.go` (`-lpthread -lm -framework CoreFoundation -framework Security`) and `link_windows.go`
      (`-lws2_32 -lbcrypt -luserenv -lntdll -ladvapi32`) remain first-pass guesses, unverified against a real
      link. They are exercised by the `smoke` job, not by `build`, so no release run has reached them yet —
      note the two sets must *union* correctly with sable's, e.g. sable adds `-liconv` on darwin and
      `-ldbghelp` on windows that ours do not list. *(2026-07-25 prebuilt-distribution entry)*

## Notes

- The coverage matrix (README) and this list are **drift-prone** — IMBH evolved twice this session
  (`IngestReceipt` shape change; new `_batches` entry points). Re-verify against upstream when the
  facade or LGTM surface moves; regenerate ✅/❌ from the two greps recorded in the 2026-07-24 journal
  entries rather than hand-editing.
- `imbh-tui` is a useful **oracle** for the LGTM/typed surface — re-diff it when closing these.
