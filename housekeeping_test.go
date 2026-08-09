package imbhgo

// housekeeping_test.go — imbh 0.8.0's segment-housekeeping surface: bounded compaction, the
// convergence rewrite a promote change leaves behind, the embedded half of out-of-process
// housekeeping (CommitPending, also folded into Maintain), and SegmentFiles on a reader — which
// answered `[]` for a fully populated database until 0.8.0 made it fallible.

import (
	"path/filepath"
	"testing"
)

// sealTwoSegments ingests two batches with a flush between them, leaving two segments in one UTC-day
// partition — the input a merge needs.
func sealTwoSegments(t *testing.T, db *DB) {
	t.Helper()
	attrs := func(i int) map[string]string { return map[string]string{"region": "eu-west"} }
	for _, batch := range [][]string{{"a", "b", "c"}, {"d", "e", "f"}} {
		if _, err := db.IngestOTLPLogs(makeLogsRequestWithAttrs(t, "checkout", batch, attrs)); err != nil {
			t.Fatalf("IngestOTLPLogs: %v", err)
		}
		if err := db.Flush(); err != nil {
			t.Fatalf("Flush: %v", err)
		}
	}
}

// TestCompactBounded checks that a bounded pass does the same work as an unbounded one on a corpus
// that fits inside the bound, and that a zero bound is refused rather than silently meaning
// "unlimited" — the reading that would turn a typo into an hour-long call.
func TestCompactBounded(t *testing.T) {
	dir := t.TempDir()
	db, err := Open(dir)
	if err != nil {
		t.Fatalf("Open: %v", err)
	}
	defer db.Close()
	sealTwoSegments(t, db)

	if _, err := db.CompactBounded(0); err == nil {
		t.Fatalf("CompactBounded(0): got nil error, want a rejection")
	}

	r, err := db.CompactBounded(1)
	if err != nil {
		t.Fatalf("CompactBounded: %v", err)
	}
	if r.SegmentsMerged < 2 || r.SegmentsCreated < 1 {
		t.Fatalf("CompactBounded report = %+v, want at least 2 segments merged into 1", r)
	}
	if n := countLogs(t, db); n != 6 {
		t.Fatalf("log count after compaction = %d, want 6", n)
	}

	// Nothing left to do is how a caller learns the corpus is compacted, so it is an empty report
	// rather than an error.
	again, err := db.CompactBounded(1)
	if err != nil {
		t.Fatalf("CompactBounded (second pass): %v", err)
	}
	if again.SegmentsMerged != 0 || again.SegmentsCreated != 0 {
		t.Fatalf("second CompactBounded = %+v, want an empty report", again)
	}
}

// TestCompactConvergesLaggingSchema covers the 0.8.0 counter that has no pre-0.8.0 equivalent. A
// partition holding one segment used to be skipped by compaction outright — nothing to merge — so a
// segment sealed before a SetPromoted never gained the new column and every query on that key kept
// paying the JSON fallback over it, forever. The rewrite is a 1 -> 1, which is why it is counted
// apart from a merge.
func TestCompactConvergesLaggingSchema(t *testing.T) {
	dir := t.TempDir()
	db, err := Open(dir)
	if err != nil {
		t.Fatalf("Open: %v", err)
	}
	defer db.Close()

	attrs := func(i int) map[string]string { return map[string]string{"region": "eu-west"} }
	if _, err := db.IngestOTLPLogs(makeLogsRequestWithAttrs(t, "checkout", []string{"a", "b"}, attrs)); err != nil {
		t.Fatalf("IngestOTLPLogs: %v", err)
	}
	if err := db.Flush(); err != nil {
		t.Fatalf("Flush: %v", err)
	}
	// One segment in the partition, sealed with no promoted columns at all.
	if _, err := db.SetPromoted([]string{"region"}); err != nil {
		t.Fatalf("SetPromoted: %v", err)
	}

	r, err := db.Compact()
	if err != nil {
		t.Fatalf("Compact: %v", err)
	}
	if r.SegmentsConverged < 1 {
		t.Fatalf("Compact report = %+v, want at least one segment converged onto the new promote set", r)
	}
	if r.SegmentsMerged != 0 {
		t.Fatalf("Compact report = %+v, want no merges (a 1 -> 1 rewrite is not a merge)", r)
	}
	if n := countLogsWithAttr(t, db, "region", "eu-west"); n != 2 {
		t.Fatalf("region filter after convergence = %d rows, want 2", n)
	}
}

// TestCommitPending drives the embedded half of out-of-process housekeeping against a database no
// external preparer has touched: the answer is an empty report, not an error. Maintain runs the same
// step, which is what keeps a long-running host from applying a housekeeper's work only at restart.
func TestCommitPending(t *testing.T) {
	dir := t.TempDir()
	db, err := Open(dir)
	if err != nil {
		t.Fatalf("Open: %v", err)
	}
	sealTwoSegments(t, db)

	p, err := db.CommitPending()
	if err != nil {
		db.Close()
		t.Fatalf("CommitPending: %v", err)
	}
	if p.Applied != 0 || p.Discarded != 0 || p.SegmentsReplaced != 0 {
		db.Close()
		t.Fatalf("CommitPending on an untouched database = %+v, want an empty report", p)
	}

	m, err := db.Maintain()
	if err != nil {
		db.Close()
		t.Fatalf("Maintain: %v", err)
	}
	if m.PendingApplied != 0 || m.PendingDiscarded != 0 || m.PendingSegmentsReplaced != 0 {
		db.Close()
		t.Fatalf("Maintain report = %+v, want the pending counters at zero", m)
	}
	if err := db.Close(); err != nil {
		t.Fatalf("Close: %v", err)
	}

	// Writer-only: a reader holds no writer lock, so it has nothing to swap into the manifest.
	ro, err := OpenReadOnly(dir)
	if err != nil {
		t.Fatalf("OpenReadOnly: %v", err)
	}
	defer ro.Close()
	if _, err := ro.CommitPending(); err == nil {
		t.Fatalf("CommitPending on a read-only handle: got nil error, want a read-only rejection")
	}
}

// TestSegmentFilesOnReader is the regression gate for the 0.8.0 fix. A read-only handle keeps no live
// segment lists — its view is derived per call from the on-disk manifest — but SegmentFiles read
// those empty lists, so it reported `[]` for a fully populated database. Nothing errored: `[]` is
// indistinguishable from "this table has no segments", so a host handing the paths to an external
// tool (DuckDB read_parquet) silently got no data.
func TestSegmentFilesOnReader(t *testing.T) {
	dir := t.TempDir()
	db, err := Open(dir)
	if err != nil {
		t.Fatalf("Open: %v", err)
	}
	sealTwoSegments(t, db)
	want, err := db.SegmentFiles(TableLogs)
	if err != nil {
		db.Close()
		t.Fatalf("SegmentFiles (writer): %v", err)
	}
	if len(want) == 0 {
		db.Close()
		t.Fatalf("SegmentFiles (writer) returned no paths after two seals")
	}
	if err := db.Close(); err != nil {
		t.Fatalf("Close: %v", err)
	}

	ro, err := OpenReadOnly(dir)
	if err != nil {
		t.Fatalf("OpenReadOnly: %v", err)
	}
	defer ro.Close()
	got, err := ro.SegmentFiles(TableLogs)
	if err != nil {
		t.Fatalf("SegmentFiles (reader): %v", err)
	}
	if len(got) != len(want) {
		t.Fatalf("SegmentFiles on a reader returned %d paths, want the writer's %d", len(got), len(want))
	}
	for _, p := range got {
		if !filepath.IsAbs(p) {
			t.Fatalf("SegmentFiles returned a non-absolute path %q", p)
		}
	}
}
