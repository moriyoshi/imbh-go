package imbhgo

// attrstats_test.go — Db::attribute_stats (imbh 0.8.0). This is also the gate that keeps the one op
// answering with upstream's own serde JSON honest: every field the Go structs in attrstats.go read is
// asserted to be populated here, so an upstream rename fails a test instead of silently decoding to a
// zero value.

import (
	"fmt"
	"strings"
	"testing"
)

// seedAttrCorpus writes one segment of n records carrying a low-cardinality key ("region", the
// archetype of a worthwhile promoted column) and a per-row-unique one ("request.id", the archetype of
// an expensive one), so both verdicts have something to separate. n is kept above imbh's
// 50-rows-per-segment floor, below which a verdict would describe the corpus rather than the key.
func seedAttrCorpus(t *testing.T, db *DB, n int) {
	t.Helper()
	bodies := make([]string, n)
	for i := range bodies {
		bodies[i] = fmt.Sprintf("event %d", i)
	}
	attrs := func(i int) map[string]string {
		return map[string]string{
			"region":     []string{"eu-west", "us-east"}[i%2],
			"request.id": fmt.Sprintf("req-%08d", i),
		}
	}
	if _, err := db.IngestOTLPLogs(makeLogsRequestWithAttrs(t, "checkout", bodies, attrs)); err != nil {
		t.Fatalf("IngestOTLPLogs: %v", err)
	}
	// Only sealed segments are measured: rows in the buffer or the unsealed WAL tail are in no segment
	// yet, so they cannot be selective within one.
	if err := db.Flush(); err != nil {
		t.Fatalf("Flush: %v", err)
	}
}

// TestAttributeStats runs the measurement over a seeded corpus and reads every field the Go mirror
// declares, including the two verdicts — which are computed by upstream's own promote_verdict /
// index_scale rather than re-derived on this side.
func TestAttributeStats(t *testing.T) {
	dir := t.TempDir()
	db, err := Open(dir)
	if err != nil {
		t.Fatalf("Open: %v", err)
	}
	defer db.Close()
	seedAttrCorpus(t, db, 200)

	rep, err := db.AttributeStats(AttrStatsOptions{})
	if err != nil {
		t.Fatalf("AttributeStats: %v", err)
	}

	if rep.Dir == "" {
		t.Fatalf("report Dir is empty — it must name the directory that was measured")
	}
	if len(rep.Scopes) != 3 {
		t.Fatalf("report Scopes = %v, want imbh's default three", rep.Scopes)
	}
	if rep.MaxKeys == 0 || rep.MaxValues == 0 {
		t.Fatalf("report caps = %d keys / %d values, want imbh's non-zero defaults", rep.MaxKeys, rep.MaxValues)
	}
	if len(rep.Levels) != 3 {
		t.Fatalf("report Levels = %v, want imbh's default 1m/1h/24h ladder", rep.Levels)
	}
	for _, lv := range rep.Levels {
		if lv.Label == "" || lv.WidthNanos <= 0 {
			t.Fatalf("ladder rung %+v is not a measured window", lv)
		}
	}
	if len(rep.SegmentsSkipped) != 0 {
		t.Fatalf("SegmentsSkipped = %v, want none (nothing removed the segment mid-scan)", rep.SegmentsSkipped)
	}
	if rep.Global.Rows != 200 || rep.Global.Segments != 1 {
		t.Fatalf("global unit = %d rows over %d segments, want 200 over 1", rep.Global.Rows, rep.Global.Segments)
	}
	if got := rep.Global.RowsPerSegment(); got != 200 {
		t.Fatalf("RowsPerSegment = %v, want 200", got)
	}
	if len(rep.Tables) == 0 {
		t.Fatalf("no per-table units — the report must break the scan down by table")
	}

	region := rep.Global.Key("region")
	if region == nil {
		t.Fatalf("no key report for \"region\"; global keys = %v", keyNames(rep.Global))
	}
	if region.Scope != ScopeAttributes {
		t.Fatalf("region scope = %q, want %q (record attributes are reported under their bare name)", region.Scope, ScopeAttributes)
	}
	if region.RowsPresent != 200 || region.RowsString != 200 {
		t.Fatalf("region rows = %d present / %d string, want 200/200", region.RowsPresent, region.RowsString)
	}
	if region.IsSampled() {
		t.Fatalf("region reports sampling at %v, but nothing here comes near the caps", region.ValuesSampleRate)
	}
	if region.DistinctEst != 2 {
		t.Fatalf("region DistinctEst = %v, want 2", region.DistinctEst)
	}
	if region.StrLenAvg <= 0 || region.StrLenMax == 0 || region.SegmentsPresent != 1 {
		t.Fatalf("region shape = %+v, want positive lengths over the one segment", region)
	}
	if region.Repetition <= 1 || region.Runs == 0 || region.EstBytesPerRow <= 0 {
		t.Fatalf("region cost terms = %+v, want a repeating key with a measured per-row cost", region)
	}
	if region.CSegment == nil || *region.CSegment <= 0 {
		t.Fatalf("region CSegment = %v, want the innermost point of the curve", region.CSegment)
	}
	if len(region.Curve) != len(rep.Levels) {
		t.Fatalf("region Curve has %d points, want one per ladder rung (%d)", len(region.Curve), len(rep.Levels))
	}
	// One segment, so sigma is 1.0 by construction — present, and saying nothing, which is exactly
	// what the report is supposed to admit.
	if region.Sigma == nil || region.Sigma.Count == 0 {
		t.Fatalf("region Sigma = %+v, want a summary over its distinct values", region.Sigma)
	}

	// The actionable list: DB-wide, attributes-scoped, ordered by rows a column would populate.
	if len(rep.PromotionCandidates) == 0 {
		t.Fatalf("no promotion candidates over a corpus with two attribute keys")
	}
	verdicts := map[string]PromotionCandidate{}
	for _, c := range rep.PromotionCandidates {
		if strings.HasPrefix(c.Name, "resource:") || strings.HasPrefix(c.Name, "scope:") {
			t.Fatalf("candidate %q is not record-attributes-scoped; a promote list cannot name it", c.Name)
		}
		verdicts[c.Name] = c
	}
	if got := verdicts["region"].Promote; got != PromoteYes {
		t.Fatalf("promote verdict for a two-valued key covering every row = %q, want %q", got, PromoteYes)
	}
	if got := verdicts["request.id"].Promote; got != PromoteCostly && got != PromoteMarginal {
		t.Fatalf("promote verdict for a per-row-unique key = %q, want %q or %q", got, PromoteCostly, PromoteMarginal)
	}
	if verdicts["region"].RowsString != 200 {
		t.Fatalf("candidate region RowsString = %d, want 200", verdicts["region"].RowsString)
	}
	// A single-segment table says nothing about pruning (sigma is 1.0 there by construction), so the
	// index verdict must be withheld rather than invented.
	if got := verdicts["request.id"].IndexScale; got != "" {
		t.Fatalf("index scale over a one-segment corpus = %q, want it withheld", got)
	}
}

// TestAttributeStatsOptions checks the knobs that bound the run, and that a malformed one fails the
// call instead of quietly measuring something else.
func TestAttributeStatsOptions(t *testing.T) {
	dir := t.TempDir()
	db, err := Open(dir)
	if err != nil {
		t.Fatalf("Open: %v", err)
	}
	defer db.Close()
	seedAttrCorpus(t, db, 60)

	scoped, err := db.AttributeStats(AttrStatsOptions{Scopes: []AttrScope{ScopeAttributes}, Windows: "none"})
	if err != nil {
		t.Fatalf("AttributeStats(scoped): %v", err)
	}
	if len(scoped.Scopes) != 1 || scoped.Scopes[0] != ScopeAttributes {
		t.Fatalf("scoped report Scopes = %v, want [attributes]", scoped.Scopes)
	}
	if len(scoped.Levels) != 0 {
		t.Fatalf("Windows \"none\" left %d ladder rungs, want none", len(scoped.Levels))
	}
	for _, k := range scoped.Global.Keys {
		if k.Scope != ScopeAttributes {
			t.Fatalf("key %q has scope %q, but the run asked for attributes only", k.Name, k.Scope)
		}
	}

	ranged, err := db.AttributeStats(AttrStatsOptions{StartNs: 1, EndNs: 2})
	if err != nil {
		t.Fatalf("AttributeStats(ranged): %v", err)
	}
	if ranged.Range == nil || *ranged.Range != [2]int64{1, 2} {
		t.Fatalf("ranged report Range = %v, want [1 2] echoed back", ranged.Range)
	}
	if ranged.Global.Segments != 0 {
		t.Fatalf("a window before every segment measured %d of them, want 0", ranged.Global.Segments)
	}

	if _, err := db.AttributeStats(AttrStatsOptions{Windows: "1h,1m"}); err == nil {
		t.Fatalf("a decreasing ladder was accepted; want the malformed spec to fail the call")
	}
	if _, err := db.AttributeStats(AttrStatsOptions{Scopes: []AttrScope{"nonsense"}}); err == nil {
		t.Fatalf("an unknown scope was accepted; want the call to fail")
	}
}

// TestAttributeStatsHandleKinds pins the two handle-shaped answers: a reader can measure (the scan
// takes no lock and writes nothing), and an in-memory database is refused rather than answered with
// an empty report — no segment exists to be selective within, which is a different answer from "no
// attributes".
func TestAttributeStatsHandleKinds(t *testing.T) {
	dir := t.TempDir()
	db, err := Open(dir)
	if err != nil {
		t.Fatalf("Open: %v", err)
	}
	seedAttrCorpus(t, db, 60)
	if err := db.Close(); err != nil {
		t.Fatalf("Close: %v", err)
	}

	ro, err := OpenReadOnly(dir)
	if err != nil {
		t.Fatalf("OpenReadOnly: %v", err)
	}
	defer ro.Close()
	rep, err := ro.AttributeStats(AttrStatsOptions{})
	if err != nil {
		t.Fatalf("AttributeStats on a reader: %v", err)
	}
	if rep.Global.Rows != 60 {
		t.Fatalf("reader measured %d rows, want 60", rep.Global.Rows)
	}

	mem, err := OpenInMemory()
	if err != nil {
		t.Fatalf("OpenInMemory: %v", err)
	}
	defer mem.Close()
	if _, err := mem.AttributeStats(AttrStatsOptions{}); err == nil {
		t.Fatalf("AttributeStats on an in-memory database: got nil error, want a refusal")
	}
}

func keyNames(u UnitReport) []string {
	names := make([]string, len(u.Keys))
	for i, k := range u.Keys {
		names[i] = k.Name
	}
	return names
}
