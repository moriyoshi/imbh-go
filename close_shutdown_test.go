package imbhgo

import (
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

	db.Close()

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
// `Db::close` is idempotent on imbh's side, and the second call here finds no registry entry at all.
func TestCloseIsIdempotent(t *testing.T) {
	db, err := Open(t.TempDir())
	if err != nil {
		t.Fatalf("Open: %v", err)
	}
	if _, err := db.IngestOTLPLogs(makeLogsRequest(t, "checkout", []string{"x"})); err != nil {
		t.Fatalf("IngestOTLPLogs: %v", err)
	}
	db.Close()
	db.Close() // must not panic, hang, or double-free
}
