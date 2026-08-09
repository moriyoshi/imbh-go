package imbhgo

// attrstats.go — attribute cardinality and per-segment selectivity (imbh 0.8.0: Db::attribute_stats,
// behind imbh's off-by-default `attrstats` feature, which rust/Cargo.toml enables). The measurement
// behind a promote list, and so the measure half of the loop SetPromoted closes.
//
// Unlike the other ops in ops.go, the reply is upstream's own serde JSON for imbh_attrstats::Report
// rather than a wire struct mirrored field-by-field in the glue — the report is a large tree whose
// whole purpose is to be read as data by something that did not derive it, and upstream ships the
// derives for exactly that (its head API sends the same bytes). The structs below mirror that JSON.
// TestAttributeStats asserts the fields read here are populated, so an upstream rename fails a test
// instead of silently decoding to a zero value.

// AttrScope names one of the three attribute columns a measurement can cover. Only ScopeAttributes
// is the scope a promote list applies to; the other two are reachable only by a segment index.
type AttrScope string

const (
	// ScopeAttributes is the per-record attributes column — the promote scope. Its keys are reported
	// under their bare names, exactly as a promote list would spell them.
	ScopeAttributes AttrScope = "attributes"
	// ScopeResource is the resource attributes column. Its keys are reported prefixed "resource:".
	ScopeResource AttrScope = "resource"
	// ScopeScope is the instrumentation-scope attributes column, reported prefixed "scope:".
	ScopeScope AttrScope = "scope"
)

// AttrStatsOptions bounds what an AttributeStats run measures and how much memory it spends. The
// zero value takes imbh's defaults: all three scopes, every sealed segment, the 1m/1h/24h ladder,
// 4096 keys and 50000 values per scan unit, 8192-row batches.
type AttrStatsOptions struct {
	// Scopes restricts the attribute columns read. Empty = all three.
	Scopes []AttrScope `json:"scopes,omitempty"`
	// StartNs and EndNs restrict the scan to segments overlapping that absolute window. Both zero =
	// every segment. Narrowing the range is part of the measurement, not a shortcut — sigma is
	// defined over the segments in a time range — and it is also what bounds the work on a large
	// database.
	StartNs int64 `json:"start,omitempty"`
	EndNs   int64 `json:"end,omitempty"`
	// Windows replaces the cardinality ladder, in imbh's own duration spelling: comma-separated,
	// innermost first, strictly increasing ("30s,5m,1h,7d"; bare digits are seconds). "none" disables
	// the ladder and the per-value memory it costs. "" keeps imbh's default. A malformed spec fails
	// the call rather than falling back.
	Windows string `json:"windows,omitempty"`
	// MaxKeys caps tracked keys per scan unit, MaxValues caps distinct values per key, before hash
	// sampling engages. 0 = imbh's default. Whenever a cap engages the affected row's sample rate
	// drops below 1 and its estimates become estimates — see KeyReport.ValuesSampleRate.
	MaxKeys   uint64 `json:"max_keys,omitempty"`
	MaxValues uint64 `json:"max_values,omitempty"`
	// BatchSize is the Parquet read batch size. 0 = imbh's default.
	BatchSize uint64 `json:"batch_size,omitempty"`
}

// SigmaSummary is the sigma distribution for one key: one sample per distinct value, unweighted by
// how often that value occurs. Sigma is the fraction of a table's segments that contain a given
// (key, value) pair, so a segment index prunes 1 - sigma. Near 1 means the index buys nothing; near
// 1/segments means it prunes almost everything.
type SigmaSummary struct {
	P50  float64 `json:"p50"`
	P90  float64 `json:"p90"`
	Max  float64 `json:"max"`
	Mean float64 `json:"mean"`
	// FracLE25 is the fraction of values whose sigma is at or below 0.25 — the long tail a segment
	// index exploits.
	FracLE25 float64 `json:"frac_le_25"`
	// Histogram counts values in ten equal-width sigma buckets, [0,0.1) .. [0.9,1.0].
	Histogram [10]uint32 `json:"histogram"`
	Count     int        `json:"count"`
}

// KeyReport is one attribute key's measurement within one scan unit.
type KeyReport struct {
	Name  string    `json:"name"`
	Scope AttrScope `json:"scope"`
	// RowsPresent counts rows carrying the key; RowsString the subset whose value is a string — the
	// only ones a promoted column would hold.
	RowsPresent uint64 `json:"rows_present"`
	RowsString  uint64 `json:"rows_string"`
	// StrLenAvg and StrLenMax describe the string values' lengths.
	StrLenAvg float64 `json:"str_len_avg"`
	StrLenMax uint32  `json:"str_len_max"`
	// SegmentsPresent counts segments the key appears in.
	SegmentsPresent uint32 `json:"segments_present"`
	// ValuesTracked is the distinct values actually held in memory. ValuesSampleRate is 1 while that
	// was exact and below 1 once MaxValues forced hash sampling — which is what makes DistinctEst and
	// PostingsEst estimates rather than counts.
	ValuesTracked    int     `json:"values_tracked"`
	ValuesSampleRate float64 `json:"values_sample_rate"`
	// DistinctEst is the estimated true distinct-value count. PostingsEst is the (key, value, segment)
	// entries a segment index would hold for this key — the direct size bound.
	DistinctEst float64       `json:"distinct_est"`
	PostingsEst float64       `json:"postings_est"`
	Sigma       *SigmaSummary `json:"sigma"`
	// Curve is the mean distinct values within one window, one entry per configured ladder level,
	// innermost first. A nil entry is a level that opened no window.
	Curve []*float64 `json:"curve"`
	// CSegment is the innermost point of that curve — distinct values within a single segment.
	CSegment *float64 `json:"c_segment"`
	// Repetition is the mean rows per (value, segment) posting: in-segment repetition.
	Repetition float64 `json:"repetition"`
	// Runs counts how often the value differed from the previous row's, over the whole scan. Low
	// means the key arrives in runs, which a promoted column's index array compresses well; near
	// RowsPresent means interleaved, which it does not.
	Runs uint64 `json:"runs"`
	// EstBytesPerRow estimates the bytes per row a promoted column would occupy before compression —
	// the dictionary plus the per-row index array, the second term being the one a postings-per-row
	// figure cannot see. Absolute values run 2-5x high (zstd exploits structure the model does not);
	// it is calibrated for *ordering* keys by cost, which is what a verdict needs.
	EstBytesPerRow float64 `json:"est_bytes_per_row"`
}

// IsSampled reports whether a cap engaged for this key, making its estimates estimates.
func (k KeyReport) IsSampled() bool { return k.ValuesSampleRate < 1.0 }

// LevelReport is one rung of the cardinality ladder, as measured.
type LevelReport struct {
	Label      string `json:"label"`
	WidthNanos int64  `json:"width_nanos"`
	// Windows counts distinct windows this width opened over the scan. 1 means the width covers
	// everything and a value near the segment count means it has collapsed onto a single segment;
	// either way the level says nothing new.
	Windows uint32 `json:"windows"`
}

// UnitReport is one scan unit — a single table, or the whole database.
type UnitReport struct {
	Label    string `json:"label"`
	Segments uint32 `json:"segments"`
	Rows     uint64 `json:"rows"`
	// KeysTracked, KeysSampleRate and KeysEst mirror the per-key sampling fields at key granularity
	// (MaxKeys is the cap that engages here).
	KeysTracked    int     `json:"keys_tracked"`
	KeysSampleRate float64 `json:"keys_sample_rate"`
	KeysEst        float64 `json:"keys_est"`
	// Windows is the windows opened per ladder level within this unit — the denominator behind Curve,
	// which differs per table.
	Windows   []uint32 `json:"windows"`
	SpanNanos int64    `json:"span_nanos"`
	// Keys is ordered most expensive segment index first (descending PostingsEst).
	Keys []KeyReport `json:"keys"`
}

// Key returns the named key's report within this unit, or nil.
func (u UnitReport) Key(name string) *KeyReport {
	for i := range u.Keys {
		if u.Keys[i].Name == name {
			return &u.Keys[i]
		}
	}
	return nil
}

// RowsPerSegment is the mean rows per segment — the ceiling on how much any value can repeat within
// one, and why a small corpus yields no promote verdict.
func (u UnitReport) RowsPerSegment() float64 {
	if u.Segments == 0 {
		return 0
	}
	return float64(u.Rows) / float64(u.Segments)
}

// Promote verdicts, as spelled by imbh_attrstats::promote_verdict. They are computed upstream, not
// re-derived here: the thresholds behind them belong in one place, and a threshold copied across an
// FFI boundary is a threshold that drifts.
const (
	// PromoteYes means string-valued, cheap enough to store, and present on enough rows.
	PromoteYes = "yes"
	// PromoteYesRare means cheap and string-valued but rare: the column is mostly NULL, which costs
	// little but only pays if the key is actually queried.
	PromoteYesRare = "yes?"
	// PromoteMarginal and PromoteCostly mean the column is in, or firmly in, the expensive regime.
	PromoteMarginal = "marginal"
	PromoteCostly   = "costly"
	// PromoteNo means too few string values for the column to populate at all.
	PromoteNo = "no"
	// PromoteUnknown means no rows, or segments too small for repetition to be observable — a verdict
	// about the corpus rather than the key, so none is given.
	PromoteUnknown = "-"
)

// IndexScaleAll is the IndexScale answer meaning pruning pays at any query width, so there is no
// horizon to name.
const IndexScaleAll = "all"

// PromotionCandidate is one DB-wide, record-attributes-scoped key — exactly the keys SetPromoted may
// name — with both verdicts. The two are independent, not branches of one: a key can want a promoted
// column (fast filtering) and a segment index (pruning) at once.
type PromotionCandidate struct {
	Name string `json:"name"`
	// RowsString is how many rows a promoted column would actually populate; the candidates are
	// ordered by it, descending.
	RowsString     uint64  `json:"rows_string"`
	EstBytesPerRow float64 `json:"est_bytes_per_row"`
	// Promote is one of the Promote* constants above.
	Promote string `json:"promote"`
	// IndexScale is the widest window width at which a segment index would still prune for this key
	// (IndexScaleAll when even the whole scan qualifies), or "" when no rung does. A segment index is
	// not something this binding can build — it is reported because the measurement answers it.
	IndexScale string `json:"index_scale"`
}

// AttrStatsReport is a whole measurement: every table, the DB-wide roll-up, the promotion verdicts,
// and what the run could not cover.
type AttrStatsReport struct {
	// Dir is the database directory as the measuring process saw it.
	Dir       string      `json:"dir"`
	Scopes    []AttrScope `json:"scopes"`
	MaxKeys   int         `json:"max_keys"`
	MaxValues int         `json:"max_values"`
	// Range is the absolute [start, end] segment window, when the scan was restricted to one.
	Range  *[2]int64     `json:"range"`
	Levels []LevelReport `json:"levels"`
	// PendingWalFrames counts unsealed WAL frames at the time of the scan: rows in no segment yet,
	// and so not measured. Flush first to include them.
	PendingWalFrames int `json:"pending_wal_frames"`
	// SegmentsSkipped names segments that could not be read (retention or compaction removed them
	// mid-scan), with the reason. A skipped segment under-counts rather than aborting the run, so it
	// has to be visible.
	SegmentsSkipped []string `json:"segments_skipped"`
	// Tables is the per-table units; Global is the DB-wide roll-up, which is the scope a promote list
	// applies at.
	Tables []UnitReport `json:"tables"`
	Global UnitReport   `json:"global"`
	// PromotionCandidates is the actionable summary: the DB-wide attributes-scoped keys with both
	// verdicts, ordered by rows a column would populate.
	PromotionCandidates []PromotionCandidate `json:"promotion_candidates"`
}

// AttributeStats measures attribute cardinality and per-segment selectivity over this database — the
// measurement behind a promote list (imbh 0.8.0: Db::attribute_stats).
//
// It answers, per attribute key: how many distinct values it has, how much of that value space lives
// inside a single segment (sigma, so how much a segment index could prune), how the count grows with
// the query window, and what a promoted column would cost per row. Feed PromotionCandidates to
// SetPromoted to act on it.
//
// Reads and changes nothing: it replays the manifest and opens each sealed segment read-only with
// just its attribute columns projected — no lock, no new column, no manifest edit — so it is safe on
// a read-only handle and safe while a writer is running, including this one. It is a full scan of
// those columns though; bound it with AttrStatsOptions.StartNs/EndNs rather than running it per
// keystroke.
//
// Only sealed segments are covered (see PendingWalFrames), and an in-memory database is an error
// rather than an empty report — no segment exists to be selective within, which is a different
// answer from "no attributes".
func (db *DB) AttributeStats(opts AttrStatsOptions) (AttrStatsReport, error) {
	var r AttrStatsReport
	err := db.callOpJSON(opAttributeStats, opts, &r)
	return r, err
}
