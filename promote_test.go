package imbhgo

// promote_test.go — the promoted key set and the retention policy as *durable database state*
// (imbh 0.8.0). Both stopped being per-handle configuration in that release, which changes what an
// omitted DbOptions field means: it now inherits what the database carries instead of resetting it.
// These are the regression gates for that reading, since getting it backwards is silent — a second
// handle would simply disagree with the first about the column layout of the same segments, or about
// when data is deleted.

import (
	"context"
	"testing"

	collogspb "go.opentelemetry.io/proto/otlp/collector/logs/v1"
	commonpb "go.opentelemetry.io/proto/otlp/common/v1"
	logspb "go.opentelemetry.io/proto/otlp/logs/v1"
	resourcepb "go.opentelemetry.io/proto/otlp/resource/v1"
	"google.golang.org/protobuf/proto"
)

// makeLogsRequestWithAttrs is makeLogsRequest with per-record attributes — what a promote list and
// the attribute-statistics scan are actually about. attrsFor supplies one record's attributes.
func makeLogsRequestWithAttrs(t *testing.T, service string, bodies []string, attrsFor func(i int) map[string]string) []byte {
	t.Helper()
	records := make([]*logspb.LogRecord, len(bodies))
	for i, body := range bodies {
		var attrs []*commonpb.KeyValue
		for k, v := range attrsFor(i) {
			attrs = append(attrs, &commonpb.KeyValue{
				Key:   k,
				Value: &commonpb.AnyValue{Value: &commonpb.AnyValue_StringValue{StringValue: v}},
			})
		}
		records[i] = &logspb.LogRecord{
			TimeUnixNano:   uint64(1_700_000_000_000_000_000 + i),
			SeverityNumber: logspb.SeverityNumber_SEVERITY_NUMBER_INFO,
			SeverityText:   "INFO",
			Body:           &commonpb.AnyValue{Value: &commonpb.AnyValue_StringValue{StringValue: body}},
			Attributes:     attrs,
		}
	}
	req := &collogspb.ExportLogsServiceRequest{
		ResourceLogs: []*logspb.ResourceLogs{{
			Resource: &resourcepb.Resource{
				Attributes: []*commonpb.KeyValue{{
					Key:   "service.name",
					Value: &commonpb.AnyValue{Value: &commonpb.AnyValue_StringValue{StringValue: service}},
				}},
			},
			ScopeLogs: []*logspb.ScopeLogs{{LogRecords: records}},
		}},
	}
	b, err := proto.Marshal(req)
	if err != nil {
		t.Fatalf("marshal OTLP: %v", err)
	}
	return b
}

// countLogsWithAttr counts logs whose attribute key equals value, over the *typed* path — which is
// the one that resolves a promoted key to its column, with the JSON fallback on the rows whose
// segment predates the promotion. Raw SQL against the attributes blob would read every row the same
// way and so could not tell the two apart.
func countLogsWithAttr(t *testing.T, db *DB, key, value string) uint64 {
	t.Helper()
	n, err := db.CountLogs(context.Background(), LogQuery{AttrEq: map[string]string{key: value}})
	if err != nil {
		t.Fatalf("CountLogs(%s=%s): %v", key, value, err)
	}
	return n
}

// TestPromotedSetIsDurable is the whole 0.8.0 promote change in one pass: the set survives a reopen
// that never mentions it, SetPromoted changes it on a live handle, a reader adopts it, and history
// written before a key was promoted stays queryable through it.
//
// That last assertion is the load-bearing one. Promotion is not retroactive — segments sealed before
// a key was promoted have no column for it — so the query layer falls back to the attributes JSON on
// exactly those rows. Before imbh 0.7.0 it emitted only the column form and a filter on a
// newly promoted key silently matched *nothing* on older segments, which is a wrong answer with no
// error attached to it.
func TestPromotedSetIsDurable(t *testing.T) {
	dir := t.TempDir()
	attrs := func(i int) map[string]string {
		return map[string]string{"region": "eu-west", "tenant": "acme"}
	}

	db, err := OpenWith(DbOptions{Path: dir, PromoteKeys: []string{"region"}})
	if err != nil {
		t.Fatalf("OpenWith: %v", err)
	}
	keys, err := db.Promoted()
	if err != nil {
		db.Close()
		t.Fatalf("Promoted: %v", err)
	}
	if !equalStrings(keys, []string{"region"}) {
		db.Close()
		t.Fatalf("Promoted = %v, want [region]", keys)
	}
	// Sealed while only "region" is promoted: these rows carry no "tenant" column, so every later
	// read of that key on them must come out of the JSON blob.
	if _, err := db.IngestOTLPLogs(makeLogsRequestWithAttrs(t, "checkout", []string{"a", "b", "c"}, attrs)); err != nil {
		db.Close()
		t.Fatalf("IngestOTLPLogs: %v", err)
	}
	if err := db.Flush(); err != nil {
		db.Close()
		t.Fatalf("Flush: %v", err)
	}

	// Promote a second key on the live handle. This seals first (batches are encoded against the set
	// in effect at ingest), and returns the set now in effect.
	inEffect, err := db.SetPromoted([]string{"region", "tenant"})
	if err != nil {
		db.Close()
		t.Fatalf("SetPromoted: %v", err)
	}
	if !equalStrings(inEffect, []string{"region", "tenant"}) {
		db.Close()
		t.Fatalf("SetPromoted returned %v, want [region tenant]", inEffect)
	}
	if _, err := db.IngestOTLPLogs(makeLogsRequestWithAttrs(t, "checkout", []string{"d", "e"}, attrs)); err != nil {
		db.Close()
		t.Fatalf("IngestOTLPLogs (post-promote): %v", err)
	}
	if err := db.Flush(); err != nil {
		db.Close()
		t.Fatalf("Flush (post-promote): %v", err)
	}
	// Both sides of the promotion answer: 3 rows from the segment with no "tenant" column, 2 from the
	// one that has it.
	if n := countLogsWithAttr(t, db, "tenant", "acme"); n != 5 {
		db.Close()
		t.Fatalf("tenant filter across the promotion = %d rows, want 5", n)
	}
	if err := db.Close(); err != nil {
		t.Fatalf("Close: %v", err)
	}

	// Reopen saying nothing about promotion at all. Pre-0.8.0 this reset the set to empty; now it
	// inherits, which is what makes the set a property of the database rather than of a handle.
	re, err := Open(dir)
	if err != nil {
		t.Fatalf("Open (reopen): %v", err)
	}
	keys, err = re.Promoted()
	if err != nil {
		re.Close()
		t.Fatalf("Promoted (reopen): %v", err)
	}
	if !equalStrings(keys, []string{"region", "tenant"}) {
		re.Close()
		t.Fatalf("Promoted after reopen = %v, want [region tenant] (an omitted PromoteKeys must inherit)", keys)
	}
	if err := re.Close(); err != nil {
		t.Fatalf("Close (reopen): %v", err)
	}

	// A reader adopts the durable set regardless of what its own builder asked for — the case that
	// used to have a writer and a reader disagreeing about the layout of the very same segments.
	ro, err := OpenWith(DbOptions{Path: dir, ReadOnly: true, PromoteKeys: []string{"something-else"}})
	if err != nil {
		t.Fatalf("OpenWith(ReadOnly): %v", err)
	}
	defer ro.Close()
	keys, err = ro.Promoted()
	if err != nil {
		t.Fatalf("Promoted (read-only): %v", err)
	}
	if !equalStrings(keys, []string{"region", "tenant"}) {
		t.Fatalf("Promoted on a reader = %v, want the durable [region tenant]", keys)
	}
	if _, err := ro.SetPromoted([]string{"region"}); err == nil {
		t.Fatalf("SetPromoted on a read-only handle: got nil error, want a read-only rejection")
	}
}

// TestResetPromoteDemotesEverything covers the one thing an omitted PromoteKeys can no longer say.
// Demotion is the safe direction — the key never left the JSON blob — so the rows must still answer.
func TestResetPromoteDemotesEverything(t *testing.T) {
	dir := t.TempDir()
	attrs := func(i int) map[string]string { return map[string]string{"region": "eu-west"} }

	db, err := OpenWith(DbOptions{Path: dir, PromoteKeys: []string{"region"}})
	if err != nil {
		t.Fatalf("OpenWith: %v", err)
	}
	if _, err := db.IngestOTLPLogs(makeLogsRequestWithAttrs(t, "checkout", []string{"a", "b"}, attrs)); err != nil {
		db.Close()
		t.Fatalf("IngestOTLPLogs: %v", err)
	}
	if err := db.Flush(); err != nil {
		db.Close()
		t.Fatalf("Flush: %v", err)
	}
	if err := db.Close(); err != nil {
		t.Fatalf("Close: %v", err)
	}

	demoted, err := OpenWith(DbOptions{Path: dir, ResetPromote: true})
	if err != nil {
		t.Fatalf("OpenWith(ResetPromote): %v", err)
	}
	defer demoted.Close()
	keys, err := demoted.Promoted()
	if err != nil {
		t.Fatalf("Promoted: %v", err)
	}
	if len(keys) != 0 {
		t.Fatalf("Promoted after ResetPromote = %v, want empty", keys)
	}
	if n := countLogsWithAttr(t, demoted, "region", "eu-west"); n != 2 {
		t.Fatalf("region filter after demotion = %d rows, want 2 (the key never left the JSON)", n)
	}
}

// TestRetentionIsDurable mirrors TestPromotedSetIsDurable for the other setting that became durable
// state: a policy set once is inherited by a handle that says nothing, and ResetRetention is the only
// way back to keep-everything.
func TestRetentionIsDurable(t *testing.T) {
	dir := t.TempDir()
	const day = uint64(24 * 60 * 60 * 1_000_000_000)

	db, err := OpenWith(DbOptions{Path: dir, RetentionDays: 7, MaxDiskBytes: 1 << 30})
	if err != nil {
		t.Fatalf("OpenWith: %v", err)
	}
	p, err := db.Retention()
	if err != nil {
		db.Close()
		t.Fatalf("Retention: %v", err)
	}
	if p.MaxAgeNs == nil || *p.MaxAgeNs != 7*day {
		db.Close()
		t.Fatalf("Retention().MaxAgeNs = %v, want %d", p.MaxAgeNs, 7*day)
	}
	if p.MaxDiskBytes == nil || *p.MaxDiskBytes != 1<<30 {
		db.Close()
		t.Fatalf("Retention().MaxDiskBytes = %v, want %d", p.MaxDiskBytes, uint64(1<<30))
	}
	if err := db.Close(); err != nil {
		t.Fatalf("Close: %v", err)
	}

	// Reopen mentioning no policy: inherits rather than clearing. A housekeeper that opened this
	// directory would otherwise apply a policy it invented from its own flags.
	re, err := Open(dir)
	if err != nil {
		t.Fatalf("Open (reopen): %v", err)
	}
	p, err = re.Retention()
	if err != nil {
		re.Close()
		t.Fatalf("Retention (reopen): %v", err)
	}
	if p.MaxAgeNs == nil || *p.MaxAgeNs != 7*day || p.MaxDiskBytes == nil || *p.MaxDiskBytes != 1<<30 {
		re.Close()
		t.Fatalf("Retention after reopen = %+v, want the stored 7d / 1GiB policy", p)
	}
	if err := re.Close(); err != nil {
		t.Fatalf("Close (reopen): %v", err)
	}

	cleared, err := OpenWith(DbOptions{Path: dir, ResetRetention: true})
	if err != nil {
		t.Fatalf("OpenWith(ResetRetention): %v", err)
	}
	defer cleared.Close()
	p, err = cleared.Retention()
	if err != nil {
		t.Fatalf("Retention (cleared): %v", err)
	}
	if p.MaxAgeNs != nil || p.MaxDiskBytes != nil {
		t.Fatalf("Retention after ResetRetention = %+v, want both bounds unset", p)
	}
}
