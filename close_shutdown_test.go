package imbhgo

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

// TestCloseSealsAndJoins is the regression gate for `imbhgo_close` performing imbh's real shutdown
// rather than merely dropping the handle out of the registry.
//
// The two properties it exists to hold are hard to observe from Go directly — a joined thread and a
// released file handle are both invisible to the API — so it asserts the one that *is* observable and
// that only a real close produces: the buffer is sealed into a segment by `Close()` itself.
//
// The flush policy is "manual", which turns every automatic trigger off. Nothing but an explicit
// Flush() or the close-time seal can move these rows out of the buffer, so a reopen finding them in
// segments can only mean `Close()` sealed them. Before the fix it did not: dropping the last `Arc`
// runs no `Drop` impl (imbh has none for `Db`), so the rows stayed buffered and came back through WAL
// replay as buffer rows instead.
//
// The companion property — that `Close()` does not return while imbh's maintenance thread is still
// running — is what makes `gate windows/amd64` stable, since an open handle there blocks the temp
// directory's removal. It cannot be asserted portably (on Linux unlinking an open file is legal, so
// the failure has no symptom), which is why the background scheduler is switched on below: this test
// at least exercises the join path rather than the trivial no-worker case.
func TestCloseSealsAndJoins(t *testing.T) {
	dir := t.TempDir()
	bodies := []string{"alpha", "bravo", "charlie"}

	db, err := OpenWith(DbOptions{
		Path: dir,
		// A background worker exists, so close() has a thread to join rather than skipping the join
		// entirely. Its interval is far longer than the test, so it cannot be what seals.
		MaintenanceBackgroundNs: int64(time.Hour),
		// Every automatic seal trigger off: the only remaining sealer is Close() itself.
		Flush: "manual",
	})
	if err != nil {
		t.Fatalf("OpenWith: %v", err)
	}
	if _, err := db.IngestOTLPLogs(makeLogsRequest(t, "checkout", bodies)); err != nil {
		t.Fatalf("IngestOTLPLogs: %v", err)
	}

	// Precondition: still buffered. If this ever fails, something else sealed and the assertion below
	// would pass for the wrong reason.
	if buffered, sealed := bufferedAndSealedRows(t, db); buffered != uint64(len(bodies)) || sealed != 0 {
		t.Fatalf("before Close: buffered=%d sealed=%d, want buffered=%d sealed=0",
			buffered, sealed, len(bodies))
	}

	if err := db.Close(); err != nil {
		t.Fatalf("Close: %v", err)
	}

	reopened, err := Open(dir)
	if err != nil {
		t.Fatalf("reopen: %v", err)
	}
	defer reopened.Close()

	buffered, sealed := bufferedAndSealedRows(t, reopened)
	if sealed != uint64(len(bodies)) || buffered != 0 {
		t.Fatalf("after Close+reopen: buffered=%d sealed=%d, want buffered=0 sealed=%d "+
			"(Close did not perform imbh's final seal)", buffered, sealed, len(bodies))
	}
	// And no rows were lost on the way through.
	if n := countLogs(t, reopened); n != int64(len(bodies)) {
		t.Fatalf("log count after Close+reopen = %d, want %d", n, len(bodies))
	}
}

// TestCloseIsIdempotent pins that the added shutdown work does not make a second Close() unsafe:
// `Db::close` is idempotent on imbh's side, and the second call here finds no registry entry at all —
// which reports success, so a doubled Close() never invents an error.
func TestCloseIsIdempotent(t *testing.T) {
	db, err := Open(t.TempDir())
	if err != nil {
		t.Fatalf("Open: %v", err)
	}
	if _, err := db.IngestOTLPLogs(makeLogsRequest(t, "checkout", []string{"x"})); err != nil {
		t.Fatalf("IngestOTLPLogs: %v", err)
	}
	if err := db.Close(); err != nil {
		t.Fatalf("first Close: %v", err)
	}
	if err := db.Close(); err != nil { // must not panic, hang, double-free, or report an error
		t.Fatalf("second Close: %v", err)
	}
}

// TestCloseReportsShutdownError is the gate for the reporting half of `Close() error`: a shutdown
// whose final seal fails must surface the cause instead of returning silently, which is what the
// old `func (db *DB) Close()` signature forced (the Rust side dropped the `Result`).
//
// The failure is injected the way imbh's own `failed_seal_restores_buffer` test does it: a regular
// file where the `logs/` partition directory has to be created makes the segment write's
// `create_dir_all` fail. That is deterministic and portable — no chmod, so it behaves the same for
// root and on Windows — and it fails the *seal*, which `Db::close()` propagates with `?`.
//
// The rows are not lost by this: they stay in the WAL, and the assertion below is that a reopen (with
// the blocker removed) replays them. That is the whole point of the doc contract on Close — an error
// means "the shutdown was not clean", not "your data is gone".
func TestCloseReportsShutdownError(t *testing.T) {
	dir := t.TempDir()
	bodies := []string{"alpha", "bravo"}

	db, err := OpenWith(DbOptions{Path: dir, Flush: "manual"})
	if err != nil {
		t.Fatalf("OpenWith: %v", err)
	}
	if _, err := db.IngestOTLPLogs(makeLogsRequest(t, "checkout", bodies)); err != nil {
		t.Fatalf("IngestOTLPLogs: %v", err)
	}

	blocker := filepath.Join(dir, "logs")
	if err := os.WriteFile(blocker, []byte("not a directory"), 0o644); err != nil {
		t.Fatalf("write blocker: %v", err)
	}

	before := liveDBs()
	err = db.Close()
	if err == nil {
		t.Fatal("Close returned nil, want the failed final seal reported")
	}
	if !strings.Contains(err.Error(), "imbhgo: close database: ") {
		t.Fatalf("Close error = %q, want the wrapped form carrying the Rust-side cause", err)
	}
	// The handle is released even on a failed shutdown — Close is not retryable, so a caller must not
	// be left holding a live id.
	if after := liveDBs(); after != before-1 {
		t.Fatalf("live DBs %d → %d across a failed Close, want one fewer (handle not released)",
			before, after)
	}
	if n := pendingQueryErrors(); n != 0 {
		t.Fatalf("pending query errors after Close = %d, want 0 (the cause slot must be drained)", n)
	}

	// Un-block and reopen: the rows the failed seal could not write are still in the WAL.
	if err := os.Remove(blocker); err != nil {
		t.Fatalf("remove blocker: %v", err)
	}
	reopened, err := Open(dir)
	if err != nil {
		t.Fatalf("reopen: %v", err)
	}
	defer reopened.Close()
	if n := countLogs(t, reopened); n != int64(len(bodies)) {
		t.Fatalf("log count after a failed Close + reopen = %d, want %d (WAL replay must not lose "+
			"the un-sealed rows)", n, len(bodies))
	}
}
