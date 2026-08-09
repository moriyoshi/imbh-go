package imbhgo

// ops.go — admin / lifecycle passthrough over sable's byte-Call path (binding plan: ops passthrough).
// Each op is [8-byte LE db id][JSON args]; the reply is JSON of a flat result struct, except Export,
// which returns raw Arrow-IPC stream bytes. imbh's own return structs carry no serde, so the Rust glue
// mirrors them field-by-field (rust/src/lib.rs).

import (
	"bytes"
	"encoding/binary"
	"encoding/json"

	"github.com/apache/arrow-go/v18/arrow"
	"github.com/apache/arrow-go/v18/arrow/ipc"
	"github.com/moriyoshi/sable"
)

// Op ids shared with rust/src/lib.rs.
const (
	opStats          uint32 = 23
	opMaintain       uint32 = 24
	opCompact        uint32 = 25
	opSnapshot       uint32 = 26
	opSegments       uint32 = 27
	opSegmentFiles   uint32 = 28
	opDurableThrough uint32 = 29
	opExport         uint32 = 30
	// imbh 0.8.0.
	opCompactBounded uint32 = 35
	opCommitPending  uint32 = 36
	opPromote        uint32 = 37
	opSetPromote     uint32 = 38
	opRetention      uint32 = 39
	opAttributeStats uint32 = 40
)

// Table names one of imbh's storage tables (logs, spans, and the five metric families). The string
// values match imbh's Table::as_str form used on the wire.
type Table string

const (
	TableLogs                Table = "logs"
	TableSpans               Table = "spans"
	TableMetricsGauge        Table = "metrics_gauge"
	TableMetricsSum          Table = "metrics_sum"
	TableMetricsHistogram    Table = "metrics_histogram"
	TableMetricsExpHistogram Table = "metrics_exp_histogram"
	TableMetricsSummary      Table = "metrics_summary"
)

// callOp frames [db id][JSON args] and runs the byte-Call op. args may be nil for the no-arg ops.
func (db *DB) callOp(op uint32, args any) ([]byte, error) {
	var body []byte
	if args != nil {
		var err error
		body, err = json.Marshal(args)
		if err != nil {
			return nil, err
		}
	}
	req := make([]byte, 8+len(body))
	binary.LittleEndian.PutUint64(req[:8], db.id)
	copy(req[8:], body)
	return sable.Call(op, req)
}

// callOpJSON runs an op and unmarshals its JSON reply into out.
func (db *DB) callOpJSON(op uint32, args any, out any) error {
	resp, err := db.callOp(op, args)
	if err != nil {
		return err
	}
	return json.Unmarshal(resp, out)
}

// TableStats is per-table storage accounting within DbStats.
type TableStats struct {
	Table           string `json:"table"`
	SegmentCount    uint64 `json:"segment_count"`
	SegmentRows     uint64 `json:"segment_rows"`
	BufferRows      uint64 `json:"buffer_rows"`
	MinTimeUnixNano *int64 `json:"min_time_unix_nano"`
	MaxTimeUnixNano *int64 `json:"max_time_unix_nano"`
}

// DbStats is a snapshot of the database's storage and ingest counters (imbh: Db::stats).
type DbStats struct {
	Tables           []TableStats `json:"tables"`
	BufferBytes      uint64       `json:"buffer_bytes"`
	WalBytes         uint64       `json:"wal_bytes"`
	DurableLSN       *uint64      `json:"durable_lsn"`
	IngestQueueDepth uint64       `json:"ingest_queue_depth"`
	IngestDropped    uint64       `json:"ingest_dropped"`
	IngestErrors     uint64       `json:"ingest_errors"`
	// IngestRejected counts metric points dropped at ingest because their (series, timestamp) was
	// already accepted. Non-zero only under DbOptions.Duplicates == "reject"; every other policy
	// takes duplicates and resolves them (or fails) at read time. (imbh 0.5.0.)
	IngestRejected uint64 `json:"ingest_rejected"`
}

// Stats returns a snapshot of storage and ingest counters. Works on readers and writers.
func (db *DB) Stats() (DbStats, error) {
	var s DbStats
	err := db.callOpJSON(opStats, nil, &s)
	return s, err
}

// MaintenanceReport summarizes a maintain() pass (imbh: Db::maintain).
type MaintenanceReport struct {
	Sealed          bool   `json:"sealed"`
	SegmentsDropped uint64 `json:"segments_dropped"`
	BytesFreed      uint64 `json:"bytes_freed"`
	// PendingApplied, PendingDiscarded and PendingSegmentsReplaced report the CommitPending half of
	// the pass, which since imbh 0.8.0 runs before retention: a maintenance tick now picks up an
	// external housekeeper's prepared segment rewrites on its own, where before this a long-running
	// host applied them only at open or close. Zero throughout unless something is preparing records.
	PendingApplied          uint64 `json:"pending_applied"`
	PendingDiscarded        uint64 `json:"pending_discarded"`
	PendingSegmentsReplaced uint64 `json:"pending_segments_replaced"`
}

// Maintain runs a maintenance pass (seal + retention enforcement). Writer-only; a read-only handle
// returns an error.
func (db *DB) Maintain() (MaintenanceReport, error) {
	var r MaintenanceReport
	err := db.callOpJSON(opMaintain, nil, &r)
	return r, err
}

// CompactionReport summarizes a compact() pass (imbh: Db::compact).
type CompactionReport struct {
	// SegmentsMerged counts segments consumed by a merge — a partition that held more than one.
	SegmentsMerged uint64 `json:"segments_merged"`
	// SegmentsConverged counts segments rewritten in place (1 -> 1) because their schema lagged the
	// promoted key set, which is not a merge and so is counted apart (imbh 0.8.0). Before that a
	// single-segment partition was skipped outright, so a partition that never gained a second
	// segment never converged after a SetPromoted and kept answering through the JSON fallback
	// forever. Expect a burst here on the first Compact after promoting a key: every segment lacking
	// the new column is rewritten once.
	SegmentsConverged uint64 `json:"segments_converged"`
	SegmentsCreated   uint64 `json:"segments_created"`
}

// Compact merges segments to reduce fragmentation, and rewrites segments whose schema lags the
// promoted key set. Writer-only.
func (db *DB) Compact() (CompactionReport, error) {
	var r CompactionReport
	err := db.callOpJSON(opCompact, nil, &r)
	return r, err
}

// CompactBounded is Compact stopping after maxPartitions UTC-day partitions have been rewritten
// (imbh 0.8.0: Db::compact_bounded). Writer-only; maxPartitions must be positive.
//
// A compaction pass costs the corpus, not the request: over a database with hundreds of day
// partitions, Compact rewrites every one. A bound makes it incremental — a slice now, the rest later
// — instead of forcing a choice between an hour-long call and never compacting. Partitions past the
// bound are untouched rather than half-done, so a capped pass is not a partial one and there is
// nothing to resume: call it again. A pass that rewrites nothing is how you learn there is nothing
// left to do.
func (db *DB) CompactBounded(maxPartitions int) (CompactionReport, error) {
	var r CompactionReport
	err := db.callOpJSON(opCompactBounded, map[string]any{"max_partitions": maxPartitions}, &r)
	return r, err
}

// PendingReport summarizes a CommitPending pass (imbh 0.8.0: Db::commit_pending).
type PendingReport struct {
	// Applied counts records validated and swapped into the manifest.
	Applied uint64 `json:"applied"`
	// Discarded counts records rejected as stale, corrupt, or built against a different promoted key
	// set. Their inputs are untouched, so the only cost is the preparer's wasted work.
	Discarded uint64 `json:"discarded"`
	// SegmentsReplaced counts input segments the applied records removed.
	SegmentsReplaced uint64 `json:"segments_replaced"`
}

// CommitPending applies the segment-rewrite records an out-of-process housekeeper prepared: validate
// each, swap it into the manifest, unlink what it replaced. Writer-only.
//
// This is the cheap half of compaction — one manifest delta — because the reading and rewriting
// happened in the other process. Maintain also commits pending records on every pass (see
// MaintenanceReport.Pending*), so a host running background maintenance need not call this at all;
// it is here for a host that seals on its own schedule.
func (db *DB) CommitPending() (PendingReport, error) {
	var r PendingReport
	err := db.callOpJSON(opCommitPending, nil, &r)
	return r, err
}

// Promoted returns the attribute keys promoted to dedicated columns, in column order (imbh 0.8.0:
// Db::promote).
//
// Since imbh 0.8.0 this is the *database's* durable set, recorded on disk and read at open — not
// whatever DbOptions.PromoteKeys this handle asked for. A reader always adopts it, so two handles on
// one directory can no longer disagree about the column layout of the same segments.
func (db *DB) Promoted() ([]string, error) {
	var keys []string
	err := db.callOpJSON(opPromote, nil, &keys)
	return keys, err
}

// SetPromoted changes the promoted attribute keys on a live database and returns the set now in
// effect (imbh 0.8.0: Db::set_promote). Writer-only. Passing an empty list demotes everything.
//
// The whole set is sent rather than a delta: promotion is an ordered list — the order is the column
// order — so a delta would ask the database to guess placement and would let two callers silently
// lose each other's change.
//
// This seals the buffer first, which is what makes the set mutable at all: batches are encoded at
// ingest against the set in effect then, and a buffer holding batches from both sides of the change
// cannot be concatenated safely. The new set is persisted, so it survives reopen and every other
// handle sees it.
//
// Existing segments are not rewritten. Ones sealed before a key was promoted have no column for it
// and are read back out of the attributes JSON on exactly those rows, so history stays queryable in
// either direction — the fallback is correct but pays a JSON parse; Compact converges those segments
// (see CompactionReport.SegmentsConverged). Demotion is the safe direction, since the key never left
// the JSON.
//
// Returns an error on a read-only handle, and after several attempts if ingest is busy enough that
// the buffer refills between every seal and the swap.
func (db *DB) SetPromoted(keys []string) ([]string, error) {
	if keys == nil {
		keys = []string{}
	}
	var inEffect []string
	err := db.callOpJSON(opSetPromote, map[string]any{"keys": keys}, &inEffect)
	return inEffect, err
}

// RetentionPolicy is the retention rules in effect (imbh 0.8.0: Db::retention). Both bounds are
// optional and combine: a segment is dropped if it is older than MaxAge or if the total on-disk size
// exceeds MaxDiskBytes (oldest first). Both nil is "keep everything".
type RetentionPolicy struct {
	// MaxAgeNs drops segments older than this many nanoseconds. nil = no age bound.
	MaxAgeNs *uint64 `json:"max_age_ns"`
	// MaxDiskBytes caps the total on-disk segment bytes. nil = no size bound.
	MaxDiskBytes *uint64 `json:"max_disk_bytes"`
}

// Retention returns the retention policy in effect. Like Promoted, this is durable database state
// since imbh 0.8.0 rather than per-handle configuration, so an external housekeeper applies the
// host's rules instead of inventing its own — and omitting DbOptions.RetentionDays inherits the
// stored policy rather than clearing it (DbOptions.ResetRetention clears it).
func (db *DB) Retention() (RetentionPolicy, error) {
	var p RetentionPolicy
	err := db.callOpJSON(opRetention, nil, &p)
	return p, err
}

// SnapshotInfo describes a snapshot written by Snapshot (imbh: Db::snapshot).
type SnapshotInfo struct {
	Dir      string `json:"dir"`
	Segments uint64 `json:"segments"`
}

// Snapshot writes a consistent copy of the database's segments into dir (created if absent).
// Writer-only.
func (db *DB) Snapshot(dir string) (SnapshotInfo, error) {
	var info SnapshotInfo
	err := db.callOpJSON(opSnapshot, map[string]string{"dir": dir}, &info)
	return info, err
}

// SegmentRef identifies one on-disk segment and its covered time range (imbh: Db::segments).
type SegmentRef struct {
	RelativePath    string `json:"relative_path"`
	MinTimeUnixNano int64  `json:"min_time_unix_nano"`
	MaxTimeUnixNano int64  `json:"max_time_unix_nano"`
	Rows            uint64 `json:"rows"`
}

// Segments lists the database's current on-disk segments.
func (db *DB) Segments() ([]SegmentRef, error) {
	var segs []SegmentRef
	err := db.callOpJSON(opSegments, nil, &segs)
	return segs, err
}

// SegmentFiles lists the on-disk file paths backing the given table (imbh: Db::segment_files).
func (db *DB) SegmentFiles(table Table) ([]string, error) {
	var files []string
	err := db.callOpJSON(opSegmentFiles, map[string]string{"table": string(table)}, &files)
	return files, err
}

// DurableThrough returns the highest LSN durably persisted, or (0, false) if nothing is durable yet
// (imbh: Db::durable_through).
func (db *DB) DurableThrough() (uint64, bool, error) {
	var w struct {
		DurableLSN *uint64 `json:"durable_lsn"`
	}
	if err := db.callOpJSON(opDurableThrough, nil, &w); err != nil {
		return 0, false, err
	}
	if w.DurableLSN == nil {
		return 0, false, nil
	}
	return *w.DurableLSN, true, nil
}

// Export returns the given table's rows over [startNs, endNs) as an Arrow-IPC stream (a self-describing
// schema + record batches), buffer unioned with segments ordered by time. Pass startNs == endNs == 0
// for the whole range. Use ExportRecords to decode. (imbh: Db::export.)
func (db *DB) Export(table Table, startNs, endNs int64) ([]byte, error) {
	return db.callOp(opExport, map[string]any{"table": string(table), "start": startNs, "end": endNs})
}

// ExportRecords is Export decoded into Arrow record batches. Each returned batch is Retained and owned
// by the caller — Release() it when done.
func (db *DB) ExportRecords(table Table, startNs, endNs int64) ([]arrow.RecordBatch, error) {
	raw, err := db.Export(table, startNs, endNs)
	if err != nil {
		return nil, err
	}
	r, err := ipc.NewReader(bytes.NewReader(raw))
	if err != nil {
		return nil, err
	}
	defer r.Release()
	var recs []arrow.RecordBatch
	for r.Next() {
		rec := r.Record()
		rec.Retain() // reader reuses/releases on the next Next(); keep our own reference
		recs = append(recs, rec)
	}
	if err := r.Err(); err != nil {
		for _, rec := range recs {
			rec.Release()
		}
		return nil, err
	}
	return recs, nil
}
