//! imbhgo — the combined Rust staticlib for the IMBH Go binding (binding plan M0).
//!
//! It embeds `imbh::Db`, registers a streaming SQL handler on sable's runtime, and exports each
//! result batch to Go zero-copy via the Arrow C Data Interface (`FFI_ArrowArray`+`FFI_ArrowSchema`).
//! Ownership of exported batches follows the plan §2 two-free protocol (validated in `proto-cdata/`).
//!
//! C ABI (see `imbhgo.h`):
//!   imbhgo_init()                        register handlers (idempotent; call before sable Init)
//!   imbhgo_open_memory() -> u64          open an ephemeral in-memory Db, return its handle id
//!   imbhgo_open(ptr,len) -> u64          open an on-disk Db at a path, return its handle id (0=err)
//!   imbhgo_close(id)                     close/drop a Db handle
//!   imbhgo_shell_free(ptr)               free a taken batch's shell (arrays owned by Go's Record)
//! and the stream op OP_SQL, driven from Go via sable's OpenStream/Next/Close.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Once};

use futures::StreamExt;
use imbh::arrow::array::{
    Array, ArrayRef, BooleanArray, Float64Array, Int64Array, StringArray, StructArray,
};
use imbh::arrow::datatypes::{DataType, Field, Schema};
use imbh::arrow::ffi::to_ffi;
use imbh::arrow::record_batch::RecordBatch;
use imbh::{Db, FFI_ArrowArray, FFI_ArrowSchema};
use imbh_lgtm::{
    EvalLimits, EvalRange, FetchBounds, ImbhQueryModel, LogFetchRequest, LogStreamSchema,
    LogsSemanticsExt, MetricKind, MetricResolution, MetricsSemanticsExt, TracesSemanticsExt,
    TranslateContext, build_log_query as lgtm_log_query, translate_logql, translate_promql,
    translate_traceql,
};
use sable::{BatchSender, Handle, Payload};

/// Op ids (shared with the Go package). Every request is prefixed with an 8-byte little-endian Db
/// handle id; the remainder is op-specific.
///
/// Stream op (S-3): request = [id][UTF-8 SQL]; response = a stream of `FfiBatch` handles, 0 at end.
const OP_SQL: u32 = 1;
/// Byte ops (S-1 Call): request = [id][OTLP protobuf export-request bytes]; response = encoded receipt.
const OP_INGEST_LOGS: u32 = 2;
const OP_INGEST_TRACES: u32 = 3;
const OP_INGEST_METRICS: u32 = 4;
/// Byte op: request = [id]; flushes (seals) the buffer. Empty response on success.
const OP_FLUSH: u32 = 5;
/// Byte op: request = [8-byte query id]; returns the query's terminal error bytes (empty = clean end),
/// removing the entry. Go fetches this after a stream ends, since the S-3 wire has no error channel
/// (a 0 handle means only "no batch"). See [`OP_SQL`] request layout below.
const OP_QUERY_ERROR: u32 = 6;
/// Typed-query stream ops (M1): request = [db id][query id][JSON query]; response = FfiBatch handles,
/// like [`OP_SQL`]. The JSON maps onto imbh's typed builders (eager `*_batches` collect + stream out).
const OP_QUERY_LOGS: u32 = 7;
const OP_QUERY_METRICS: u32 = 8;
const OP_QUERY_SPAN_METRICS: u32 = 9;
/// LGTM-stack query languages (PromQL / LogQL / TraceQL). Stream ops: request = [db id][query id]
/// [JSON {query,start,end,step}]; results are mapped to Arrow and streamed like any other query.
/// Series (PromQL/LogQL) → columns `labels` (JSON), `timestamp` (ns), `value`; TraceQL → `trace_id`,
/// `span_id`.
const OP_PROMQL: u32 = 10;
const OP_LOGQL: u32 = 11;
const OP_TRACEQL: u32 = 12;
/// Fetch one trace's spans as Arrow. Request = [db id][query id][JSON {trace_id: "<hex>"}]; response =
/// the `SPAN_COLS` projection of that trace's spans. Pairs with TraceQL, which yields matching ids.
const OP_GET_TRACE: u32 = 13;
/// Raw metric samples as Arrow (`metrics().points_batches`). Request = [db id][query id][JSON
/// {metric,kind,filters,start,end,limit}]; response = the point projection (point_time, metric,
/// service, attributes, temporality, is_monotonic, then value | explicit_bounds+bucket_counts).
const OP_METRIC_POINTS: u32 = 14;
/// Metadata-discovery stream ops (read-only catalog surface). Each maps a flat `Vec<T>` from imbh's
/// async discovery API onto ONE Arrow batch, streamed out the shared FfiBatch path:
/// `OP_ATTR_NAMES` (`attrs().names`) → column `name`; `OP_ATTR_VALUES` (`attrs().values`, JSON
/// `{"key"}`) → column `value`; `OP_METRIC_CATALOG` (`metrics().catalog`) → `metric,unit,temporality,
/// kind`; `OP_METRIC_SERIES` (`metrics().series`, JSON `{"metric"}`) → column `labels` (canonical JSON).
/// `OP_METRIC_EXEMPLARS` (`metrics().exemplars`, JSON `{"metric"}`) → columns `time`, `value`,
/// `trace_id`/`span_id` (null when the exemplar carries none), `attributes`. `OP_LOG_VOLUME`
/// (`logs().volume_by`, JSON = the log-query wire plus `step_ns` and `group_by`) → columns
/// `bucket_time`, `labels` (canonical JSON of the label pairs), `count`.
const OP_ATTR_NAMES: u32 = 15;
const OP_ATTR_VALUES: u32 = 16;
const OP_METRIC_CATALOG: u32 = 17;
const OP_METRIC_SERIES: u32 = 18;
const OP_METRIC_EXEMPLARS: u32 = 19;
const OP_LOG_VOLUME: u32 = 20;
/// Trace search (`traces().search`, JSON = the trace-query wire) → one Arrow batch of trace summaries:
/// columns `trace_id` (Utf8 hex), `root_service`/`root_name` (Utf8, null when absent), `start_time`
/// (Int64), `duration_ns` (Int64), `span_count` (Int64), `error` (Boolean). No upstream Arrow form —
/// the `Vec<TraceSummary>` is mapped binding-side like the discovery handlers.
const OP_TRACE_SEARCH: u32 = 21;
/// Instant metric query (`metrics().instant`, JSON = the metric-query wire, same as `OP_QUERY_METRICS`)
/// → one Arrow batch shaped like the LGTM series batch: `labels` (Utf8 canonical JSON), `timestamp`
/// (Int64 ns), `value` (Float64). Exactly one row per series — the last sample of each range series
/// (Vector semantics).
const OP_METRIC_INSTANT: u32 = 22;
/// Admin / lifecycle byte ops (S-1 Call). Request = `[8-byte db id][JSON args]` (args empty for the
/// no-arg ops); response = JSON of a flat wire struct — the imbh return structs (`DbStats`,
/// `MaintenanceReport`, …) derive no serde, so each is mirrored field-by-field below — except
/// `OP_EXPORT`, which returns raw Arrow-IPC stream bytes. Writer-only ops (`maintain`/`compact`/
/// `snapshot`) surface imbh's read-only rejection as a Go error. See the `*_handler`s below.
const OP_STATS: u32 = 23;
const OP_MAINTAIN: u32 = 24;
const OP_COMPACT: u32 = 25;
const OP_SNAPSHOT: u32 = 26;
const OP_SEGMENTS: u32 = 27;
const OP_SEGMENT_FILES: u32 = 28;
const OP_DURABLE_THROUGH: u32 = 29;
const OP_EXPORT: u32 = 30;
/// Paged log query. `OP_LOG_PAGE` is a stream op (request = [db id][query id][JSON = the log-query wire
/// plus an opaque `after` cursor]); it streams the page's rows as Arrow like `OP_QUERY_LOGS`, and — via
/// `query_batches_with_stats` — stashes the page's `{next, stats}` for `OP_LOG_PAGE_META` to return.
/// `OP_LOG_PAGE_META` is a byte op (request = [8-byte query id]) that Go fetches after draining the
/// stream (mirroring `OP_QUERY_ERROR`'s out-of-band delivery, since the stream wire carries no scalars).
const OP_LOG_PAGE: u32 = 31;
const OP_LOG_PAGE_META: u32 = 32;

/// Log count. A byte op (request = [8-byte db id][JSON = the log-query wire]) that runs imbh's
/// `logs().count(filter)` — a `count(*)` over the filter, ignoring limit/direction — and returns the
/// total as an 8-byte little-endian `u64`. No streaming and no Arrow, so it stays off the two-free
/// batch-ownership path entirely (like the other byte ops).
const OP_LOG_COUNT: u32 = 33;

/// Metric label dimensions (`metrics().dimensions`, JSON `{"metric"}`, imbh 0.7.0) → one Arrow batch
/// of `label`, `value` (both Utf8): the flat (name, value) pairs, sorted by name then value, which Go
/// regroups into one `MetricDimension` per name. Flat rather than a nested list because upstream
/// yields every key from a value it observed, so a key with no values cannot occur and the flattening
/// loses nothing. Kind-agnostic — unlike evaluating a bare selector, it answers for a cumulative
/// histogram too — and it reports the promoted `service` column under the `service` key, which is why
/// it complements rather than replaces [`OP_METRIC_SERIES`]'s raw per-series attribute sets.
const OP_METRIC_DIMENSIONS: u32 = 34;

/// imbh 0.8.0's admin additions, all byte ops on the `[8-byte db id][JSON args]` shape above.
///
/// `OP_COMPACT_BOUNDED` (`{"max_partitions"}`) is [`OP_COMPACT`] with a bound on the partitions one
/// pass rewrites — the incremental form of an operation whose cost follows the corpus rather than the
/// request. `OP_COMMIT_PENDING` is the embedded half of out-of-process housekeeping: validate and
/// apply the segment-rewrite records an external preparer left behind (one manifest delta; the
/// rewriting already happened elsewhere).
///
/// `OP_PROMOTE` / `OP_SET_PROMOTE` (`{"keys"}`) and `OP_RETENTION` read and write what became
/// **durable database state** in 0.8.0. Both answer what the *database* carries rather than what this
/// handle's builder asked for, which is the point of the change: two handles on one directory can no
/// longer disagree about the column layout of the same segments, or about when data is deleted. Both
/// setters/readers return the set now in effect, so a caller never has to re-read to find out.
const OP_COMPACT_BOUNDED: u32 = 35;
const OP_COMMIT_PENDING: u32 = 36;
const OP_PROMOTE: u32 = 37;
const OP_SET_PROMOTE: u32 = 38;
const OP_RETENTION: u32 = 39;

/// Attribute cardinality / per-segment selectivity (`Db::attribute_stats`, imbh 0.8.0 behind its
/// off-by-default `attrstats` feature) — the measurement behind a `promote` list, and so the
/// measure half of the loop [`OP_SET_PROMOTE`] closes.
///
/// Unlike every other op here, the reply is **upstream's own serde JSON** for
/// `imbh_attrstats::Report` rather than a wire struct mirrored field-by-field. Mirroring buys
/// compile-time breakage when a field moves, which is why the others do it; it is the wrong trade for
/// this one. The report is ~40 fields across five nested types whose whole purpose is to be read as
/// data by something that did not derive it — upstream ships the derives for exactly that reason
/// (`imbh-attrstats/serde`, which imbh's `serde` feature forwards) and sends the same bytes over its
/// own head API. `TestAttributeStats` asserts the fields Go actually reads are populated, so a rename
/// upstream fails a test rather than silently decoding to a zero value.
const OP_ATTRIBUTE_STATS: u32 = 40;

/// The `OP_SQL` request carries a Go-generated query id after the Db id so a terminal query error can
/// be reported back out-of-band: `[8-byte db id][8-byte query id][UTF-8 SQL]`.
static QUERY_ERRORS: LazyLock<Mutex<HashMap<u64, Vec<u8>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Record a stream query's terminal error, keyed by its query id, for Go to fetch on end-of-stream.
fn store_query_error(query_id: u64, msg: &str) {
    QUERY_ERRORS
        .lock()
        .unwrap()
        .insert(query_id, msg.as_bytes().to_vec());
}

/// Record why a direct C call failed under `err_id`, and return the `0` that ABI reports as "error".
///
/// The `imbhgo_open*` and `imbhgo_close` entry points are direct C calls, not sable ops, so they have
/// only a `u64` return with no room for a message — every open failure used to collapse to `0` and Go
/// had to invent "open database at <path> failed", discarding the actual cause (wrong permissions,
/// another writer holding `writer.lock`, an unsupported platform). Go therefore passes a
/// caller-allocated id, drawn from the same counter as query ids so the two can share one slot map,
/// and fetches the message through the existing `OP_QUERY_ERROR` byte-Call. `err_id == 0` means the
/// caller does not want it. Note the shared convention this imposes on every such entry point: **`0`
/// is the failure return** — a handle id for the opens, a success flag for the close.
fn store_direct_error(err_id: u64, e: impl std::fmt::Display) -> u64 {
    if err_id != 0 {
        store_query_error(err_id, &e.to_string());
    }
    0
}

/// Page metadata (`{next, stats}` JSON) for a paged log query, keyed by its query id. Stashed by the
/// paging stream handler before it streams rows; fetched (and removed) by `OP_LOG_PAGE_META` once Go
/// has drained the stream. Mirrors `QUERY_ERRORS`: the S-3 stream wire carries only batch handles, so
/// scalar page metadata rides this out-of-band byte-Call slot.
static PAGE_META: LazyLock<Mutex<HashMap<u64, Vec<u8>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

// --- Db handle registry: an opaque u64 id → Arc<imbh::Db>, so the stateless stream handler can
//     recover its Db from the id prefixed on each request. ------------------------------------------
static DBS: LazyLock<Mutex<HashMap<u64, Arc<Db>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static DB_CTR: AtomicU64 = AtomicU64::new(1);

fn insert_db(db: Arc<Db>) -> u64 {
    let id = DB_CTR.fetch_add(1, Ordering::Relaxed);
    DBS.lock().unwrap().insert(id, db);
    id
}

fn lookup_db(id: u64) -> Option<Arc<Db>> {
    DBS.lock().unwrap().get(&id).cloned()
}

// --- Zero-copy batch handoff (plan §2). --------------------------------------------------------------

/// One result batch handed to Go: array + schema behind one pointer. `#[repr(C)]` so Go takes the
/// two fields at fixed offsets (array first).
#[repr(C)]
struct FfiBatch {
    array: FFI_ArrowArray,
    schema: FFI_ArrowSchema,
}

/// Live `FfiBatch` shells (created − freed). Every exported batch is freed exactly once via either
/// `imbhgo_shell_free` (taken) or `imbhgo_batch_release` (abandoned), so this returns to 0 once all
/// cursors are drained/closed. Exposed via `imbhgo_live_batches` for the leak gate; a non-zero value
/// after quiescence means a leaked shell, a negative value means a double free.
static LIVE_BATCHES: AtomicI64 = AtomicI64::new(0);

/// Export a `RecordBatch` as a boxed `FfiBatch`, returning `Payload::Handle` for sable to deliver.
/// `release` is the abandoned-path free (full drop) sable calls if Go never takes the batch.
fn export_batch(batch: imbh::arrow::record_batch::RecordBatch) -> Result<Payload, String> {
    let sa = StructArray::from(batch);
    let (array, schema) = to_ffi(&sa.into_data()).map_err(|e| e.to_string())?;
    let ptr = Box::into_raw(Box::new(FfiBatch { array, schema })) as u64;
    LIVE_BATCHES.fetch_add(1, Ordering::Relaxed);
    // sable's Handle carries the ptr + the abandoned-path release; its own Drop calls `release` if the
    // Payload is dropped without Go taking it (e.g. a buffered batch when the cursor is closed).
    Ok(Payload::Handle(Handle::new(ptr, imbhgo_batch_release)))
}

/// Taken path: Go imported the batch (its Record owns the buffers). Free ONLY the shell; `forget` the
/// FFI structs so their Drop does not double-release. (arrow-go nulls the source on import anyway —
/// see proto-cdata — but forget keeps both paths uniform and future-proof.)
///
/// # Safety
/// `ptr` must be a value previously handed to Go by this library for the taken path and not yet freed;
/// it is reconstructed into the owning box exactly once. Passing any other value, or calling twice with
/// the same `ptr`, is undefined behaviour.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn imbhgo_shell_free(ptr: u64) {
    if ptr != 0 {
        std::mem::forget(*unsafe { Box::from_raw(ptr as *mut FfiBatch) });
        LIVE_BATCHES.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Abandoned path: a batch Go never imported (buffered when a cursor was closed). Full drop → the FFI
/// structs release the still-live buffers, then the shell is freed. This is the `Payload::Handle`
/// release callback.
unsafe extern "C" fn imbhgo_batch_release(ptr: u64) {
    if ptr != 0 {
        drop(unsafe { Box::from_raw(ptr as *mut FfiBatch) });
        LIVE_BATCHES.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Test/observability accessors for the leak gate.
#[unsafe(no_mangle)]
pub extern "C" fn imbhgo_live_batches() -> i64 {
    LIVE_BATCHES.load(Ordering::Relaxed)
}

/// Count of Db handles currently open (registry size).
#[unsafe(no_mangle)]
pub extern "C" fn imbhgo_live_dbs() -> u64 {
    DBS.lock().unwrap().len() as u64
}

/// Count of un-fetched terminal query errors still held (should drain to 0 as Go fetches them).
#[unsafe(no_mangle)]
pub extern "C" fn imbhgo_pending_query_errors() -> u64 {
    QUERY_ERRORS.lock().unwrap().len() as u64
}

// --- The streaming SQL handler (S-3): parse [id][sql], run imbh's lazy stream, send each batch. -----

/// Byte-Call handler: return (and remove) a query's terminal error bytes; empty if it ended cleanly.
/// Go fetches this once its stream reports end-of-stream. Request = [8-byte query id].
async fn query_error_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    if req.len() < 8 {
        return Ok(Payload::Bytes(Vec::new()));
    }
    let query_id = u64::from_le_bytes(req[..8].try_into().unwrap());
    let err = QUERY_ERRORS
        .lock()
        .unwrap()
        .remove(&query_id)
        .unwrap_or_default();
    Ok(Payload::Bytes(err))
}

/// Parse the 8-byte Db id prefix, returning `(id, body)` where `body` is the remainder.
fn split_req(req: &[u8]) -> Option<(u64, &[u8])> {
    if req.len() < 8 {
        return None;
    }
    let id = u64::from_le_bytes(req[..8].try_into().ok()?);
    Some((id, &req[8..]))
}

/// Encode an `IngestReceipt` as a fixed 26-byte little-endian record the Go side decodes:
/// accepted(u64) | rejected(u64) | lsn(u64) | durable(u8) | queued(u8).
fn encode_receipt(r: &imbh::IngestReceipt) -> Vec<u8> {
    let mut b = Vec::with_capacity(26);
    b.extend_from_slice(&r.accepted.to_le_bytes());
    b.extend_from_slice(&r.rejected.to_le_bytes());
    // `lsn` is `Option<Lsn>` (Lsn = NonZero<u64>): None while queued for the async-ingest worker.
    // Encode absent as 0, which the Go side reads alongside the `queued` flag.
    b.extend_from_slice(&r.lsn.map(|l| l.get()).unwrap_or(0).to_le_bytes());
    b.push(r.durable as u8);
    b.push(r.is_queued() as u8);
    b
}

/// OTLP signal selector for the shared ingest handler.
#[derive(Clone, Copy)]
enum Signal {
    Logs,
    Traces,
    Metrics,
}

/// Byte-Call handler: ingest OTLP export-request bytes into the addressed Db, returning the encoded
/// receipt (or error bytes, which sable delivers as a Go error).
async fn ingest_handler(sig: Signal, req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, body) = split_req(&req).ok_or_else(|| b"imbhgo: short request".to_vec())?;
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    let receipt = match sig {
        Signal::Logs => db.ingest_otlp_logs(body).await,
        Signal::Traces => db.ingest_otlp_traces(body).await,
        Signal::Metrics => db.ingest_otlp_metrics(body).await,
    };
    receipt
        .map(|r| Payload::Bytes(encode_receipt(&r)))
        .map_err(|e| e.to_string().into_bytes())
}

/// Byte-Call handler: flush (seal) the addressed Db's buffer. Empty response on success.
async fn flush_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, _) = split_req(&req).ok_or_else(|| b"imbhgo: short request".to_vec())?;
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    db.flush()
        .await
        .map(|_| Payload::Bytes(Vec::new()))
        .map_err(|e| e.to_string().into_bytes())
}

// --- Admin / lifecycle byte ops: map imbh's Db maintenance/introspection methods onto byte-`Call`
//     ops. imbh's return structs derive no serde, so each is mirrored into a serde wire struct and
//     serialized to JSON (or returned as raw Arrow-IPC bytes for `export`). ---------------------------

/// Parse `[8-byte db id][JSON args]`, deserializing the trailing body into `A` (empty body → default).
fn split_json_req<A: serde::de::DeserializeOwned + Default>(req: &[u8]) -> Result<(u64, A), Vec<u8>> {
    let (id, body) = split_req(req).ok_or_else(|| b"imbhgo: short request".to_vec())?;
    let args = if body.is_empty() {
        A::default()
    } else {
        serde_json::from_slice(body).map_err(|e| format!("imbhgo: bad args: {e}").into_bytes())?
    };
    Ok((id, args))
}

/// Serialize a wire struct to a JSON `Payload::Bytes` (mapping a serialization failure to error bytes).
fn json_payload<T: serde::Serialize>(v: &T) -> Result<Payload, Vec<u8>> {
    serde_json::to_vec(v)
        .map(Payload::Bytes)
        .map_err(|e| e.to_string().into_bytes())
}

/// Resolve a table name (imbh's `Table::as_str` form, e.g. `"logs"`, `"metrics_gauge"`) to a `Table`.
/// `Table` has no `FromStr`, so we scan `Table::ALL`.
fn table_from_str(s: &str) -> Option<imbh::Table> {
    imbh::Table::ALL.iter().copied().find(|t| t.as_str() == s)
}

#[derive(serde::Serialize)]
struct TableStatsWire {
    table: String,
    segment_count: u64,
    segment_rows: u64,
    buffer_rows: u64,
    min_time_unix_nano: Option<i64>,
    max_time_unix_nano: Option<i64>,
}

#[derive(serde::Serialize)]
struct DbStatsWire {
    tables: Vec<TableStatsWire>,
    buffer_bytes: u64,
    wal_bytes: u64,
    durable_lsn: Option<u64>,
    ingest_queue_depth: u64,
    ingest_dropped: u64,
    ingest_errors: u64,
    /// imbh 0.5.0: points dropped by `Duplicates::Reject`. Stays 0 under every other policy.
    ingest_rejected: u64,
}

async fn stats_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, _) = split_req(&req).ok_or_else(|| b"imbhgo: short request".to_vec())?;
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    let s = db.stats().await.map_err(|e| e.to_string().into_bytes())?;
    let wire = DbStatsWire {
        tables: s
            .tables
            .iter()
            .map(|t| TableStatsWire {
                table: t.table.as_str().to_string(),
                segment_count: t.segment_count,
                segment_rows: t.segment_rows,
                buffer_rows: t.buffer_rows,
                min_time_unix_nano: t.min_time_unix_nano,
                max_time_unix_nano: t.max_time_unix_nano,
            })
            .collect(),
        buffer_bytes: s.buffer_bytes as u64,
        wal_bytes: s.wal_bytes,
        durable_lsn: s.durable_lsn.map(|l| l.get()),
        ingest_queue_depth: s.ingest_queue_depth as u64,
        ingest_dropped: s.ingest_dropped,
        ingest_errors: s.ingest_errors,
        ingest_rejected: s.ingest_rejected,
    };
    json_payload(&wire)
}

#[derive(serde::Serialize)]
struct MaintenanceReportWire {
    sealed: bool,
    segments_dropped: u64,
    bytes_freed: u64,
    // imbh 0.8.0: a pass now commits pending housekeeping records (see `OP_COMMIT_PENDING`) before
    // retention, so it reports what it took from the preparer as well as what it dropped.
    pending_applied: u64,
    pending_discarded: u64,
    pending_segments_replaced: u64,
}

async fn maintain_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, _) = split_req(&req).ok_or_else(|| b"imbhgo: short request".to_vec())?;
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    let r = db.maintain().await.map_err(|e| e.to_string().into_bytes())?;
    json_payload(&MaintenanceReportWire {
        sealed: r.sealed,
        segments_dropped: r.segments_dropped,
        bytes_freed: r.bytes_freed,
        pending_applied: r.pending_applied,
        pending_discarded: r.pending_discarded,
        pending_segments_replaced: r.pending_segments_replaced,
    })
}

#[derive(serde::Serialize)]
struct CompactionReportWire {
    segments_merged: u64,
    // imbh 0.8.0: segments rewritten 1 -> 1 because their schema lagged the live promote set.
    // Counted apart from a merge so `segments_merged` stays literally true.
    segments_converged: u64,
    segments_created: u64,
}

fn compaction_report_wire(r: &imbh::CompactionReport) -> CompactionReportWire {
    CompactionReportWire {
        segments_merged: r.segments_merged,
        segments_converged: r.segments_converged,
        segments_created: r.segments_created,
    }
}

async fn compact_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, _) = split_req(&req).ok_or_else(|| b"imbhgo: short request".to_vec())?;
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    let r = db.compact().await.map_err(|e| e.to_string().into_bytes())?;
    json_payload(&compaction_report_wire(&r))
}

#[derive(serde::Deserialize, Default)]
struct CompactBoundedArgs {
    #[serde(default)]
    max_partitions: u64,
}

/// `Db::compact_bounded` — [`compact_handler`] stopping after `max_partitions` partitions have been
/// rewritten. A pass costs the *corpus*, not the request, so a bound is what makes compaction
/// incremental on a database with hundreds of day-partitions. Partitions past the bound are
/// untouched rather than half-done, so there is nothing to resume: call it again.
async fn compact_bounded_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, args): (u64, CompactBoundedArgs) = split_json_req(&req)?;
    if args.max_partitions == 0 {
        return Err(b"imbhgo: compact_bounded requires max_partitions > 0".to_vec());
    }
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    let r = db
        .compact_bounded(args.max_partitions as usize)
        .await
        .map_err(|e| e.to_string().into_bytes())?;
    json_payload(&compaction_report_wire(&r))
}

#[derive(serde::Serialize)]
struct PendingReportWire {
    applied: u64,
    discarded: u64,
    segments_replaced: u64,
}

/// `Db::commit_pending` — the embedded half of imbh 0.8.0's out-of-process housekeeping: validate the
/// segment-rewrite records an external `imbh-housekeeper` prepared, swap them into the manifest, and
/// unlink what they replaced. Writer-only. The expensive half (reading and rewriting the segments)
/// happened in the other process; this is one manifest delta.
async fn commit_pending_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, _) = split_req(&req).ok_or_else(|| b"imbhgo: short request".to_vec())?;
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    let r = db
        .commit_pending()
        .await
        .map_err(|e| e.to_string().into_bytes())?;
    json_payload(&PendingReportWire {
        applied: r.applied,
        discarded: r.discarded,
        segments_replaced: r.segments_replaced,
    })
}

/// `Db::promote()` — the promoted attribute keys the *database* carries, which since imbh 0.8.0 is
/// durable state in `db.info` rather than whatever this handle's builder asked for.
async fn promote_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, _) = split_req(&req).ok_or_else(|| b"imbhgo: short request".to_vec())?;
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    let keys: Vec<String> = db.promote().keys().to_vec();
    json_payload(&keys)
}

#[derive(serde::Deserialize, Default)]
struct SetPromoteArgs {
    #[serde(default)]
    keys: Vec<String>,
}

/// `Db::set_promote` — change the promoted key set on a live database. Writer-only, and it seals
/// first: batches are encoded at ingest against the set in effect then, so a buffer holding batches
/// from both sides of the change cannot be concatenated. Existing segments are not rewritten (the
/// query layer reads a promoted key out of the JSON blob on the rows whose segment lacks the column),
/// so history stays queryable across a change in either direction; `compact` converges them.
///
/// An empty `keys` list demotes everything, which is a legitimate request rather than a no-op — it is
/// the reason the Go side sends the whole set rather than a delta.
async fn set_promote_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, args): (u64, SetPromoteArgs) = split_json_req(&req)?;
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    db.set_promote(imbh::Promote::new(args.keys))
        .await
        .map_err(|e| e.to_string().into_bytes())?;
    let keys: Vec<String> = db.promote().keys().to_vec();
    json_payload(&keys)
}

#[derive(serde::Serialize)]
struct RetentionWire {
    max_age_ns: Option<u64>,
    max_disk_bytes: Option<u64>,
}

/// `Db::retention()` — the retention policy in effect, likewise durable state since imbh 0.8.0. Both
/// bounds are optional and independent: `null`/`null` is "keep everything".
async fn retention_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, _) = split_req(&req).ok_or_else(|| b"imbhgo: short request".to_vec())?;
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    let r = db.retention();
    json_payload(&RetentionWire {
        // Saturating rather than `as`: a policy is a duration a host typed, so an overflow here would
        // be a wrong number reported as a right one.
        max_age_ns: r
            .max_age()
            .map(|d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)),
        max_disk_bytes: r.disk_budget(),
    })
}

#[derive(serde::Deserialize, Default)]
struct SnapshotArgs {
    #[serde(default)]
    dir: String,
}

#[derive(serde::Serialize)]
struct SnapshotInfoWire {
    dir: String,
    segments: u64,
}

async fn snapshot_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, args): (u64, SnapshotArgs) = split_json_req(&req)?;
    if args.dir.is_empty() {
        return Err(b"imbhgo: snapshot requires a destination dir".to_vec());
    }
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    let info = db
        .snapshot(&args.dir)
        .await
        .map_err(|e| e.to_string().into_bytes())?;
    json_payload(&SnapshotInfoWire {
        dir: info.dir.to_string_lossy().into_owned(),
        segments: info.segments,
    })
}

#[derive(serde::Serialize)]
struct SegmentRefWire {
    relative_path: String,
    min_time_unix_nano: i64,
    max_time_unix_nano: i64,
    rows: u64,
}

async fn segments_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, _) = split_req(&req).ok_or_else(|| b"imbhgo: short request".to_vec())?;
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    let wire: Vec<SegmentRefWire> = db
        .segments()
        .iter()
        .map(|s| SegmentRefWire {
            relative_path: s.relative_path.clone(),
            min_time_unix_nano: s.min_time_unix_nano,
            max_time_unix_nano: s.max_time_unix_nano,
            rows: s.rows,
        })
        .collect();
    json_payload(&wire)
}

#[derive(serde::Deserialize, Default)]
struct TableArg {
    #[serde(default)]
    table: String,
}

async fn segment_files_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, args): (u64, TableArg) = split_json_req(&req)?;
    let table = table_from_str(&args.table)
        .ok_or_else(|| format!("imbhgo: unknown table {:?}", args.table).into_bytes())?;
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    // Fallible since imbh 0.8.0: a read-only handle keeps no live segment lists, so this now reads a
    // fresh on-disk snapshot and must be able to report an I/O failure. It used to return the empty
    // in-RAM list on a reader — indistinguishable from "this table has no segments".
    let files: Vec<String> = db
        .segment_files(table)
        .map_err(|e| e.to_string().into_bytes())?
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    json_payload(&files)
}

#[derive(serde::Deserialize, Default)]
struct AttrStatsArgs {
    /// `"attributes"` / `"resource"` / `"scope"`; empty keeps imbh's default (all three).
    #[serde(default)]
    scopes: Vec<String>,
    #[serde(default)]
    start: i64,
    #[serde(default)]
    end: i64,
    /// Comma-separated duration ladder in upstream's own spelling (`"1m,1h,24h"`), `"none"` to
    /// disable it, empty to keep imbh's default. Reusing `Options::with_window_spec` rather than
    /// inventing a list wire keeps one parser and one error message for a malformed rung.
    #[serde(default)]
    windows: String,
    #[serde(default)]
    max_keys: u64,
    #[serde(default)]
    max_values: u64,
    #[serde(default)]
    batch_size: u64,
}

/// `Db::attribute_stats` — see [`OP_ATTRIBUTE_STATS`] for why this one op answers with upstream's
/// serde JSON instead of a mirrored wire struct.
///
/// Works on readers and writers alike: it takes no lock, opens each sealed segment read-only with
/// just its attribute columns projected, and writes nothing. It is a full scan of those columns
/// though, so the `start`/`end` window is part of bounding the work. An in-memory database is
/// refused by imbh rather than answered empty — no segment exists to be selective within, which is
/// a different answer from "no attributes".
async fn attribute_stats_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, args): (u64, AttrStatsArgs) = split_json_req(&req)?;
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;

    let mut opts = imbh_attrstats::Options::default();
    if !args.scopes.is_empty() {
        opts.scopes = args
            .scopes
            .iter()
            .map(|s| match s.as_str() {
                "attributes" => Ok(imbh_attrstats::AttrScope::Attributes),
                "resource" => Ok(imbh_attrstats::AttrScope::Resource),
                "scope" => Ok(imbh_attrstats::AttrScope::Scope),
                other => Err(format!("imbhgo: unknown attribute scope {other:?}").into_bytes()),
            })
            .collect::<Result<Vec<_>, Vec<u8>>>()?;
    }
    // Both bounds zero ⇒ every segment; otherwise the absolute [start, end] window. Same convention
    // as `OP_EXPORT`'s range.
    if args.start != 0 || args.end != 0 {
        opts.range = Some((args.start, args.end));
    }
    if !args.windows.trim().is_empty() {
        opts = opts
            .with_window_spec(&args.windows)
            .map_err(|e| e.to_string().into_bytes())?;
    }
    if args.max_keys > 0 {
        opts.max_keys = args.max_keys as usize;
    }
    if args.max_values > 0 {
        opts.max_values = args.max_values as usize;
    }
    if args.batch_size > 0 {
        opts.batch_size = args.batch_size as usize;
    }

    let report = db
        .attribute_stats(&opts)
        .await
        .map_err(|e| e.to_string().into_bytes())?;
    let promotion_candidates = report
        .promotion_candidates()
        .iter()
        .map(|k| PromotionCandidateWire {
            name: k.name.clone(),
            rows_string: k.rows_string,
            est_bytes_per_row: k.est_bytes_per_row,
            promote: report.promote_verdict(k),
            index_scale: report.index_scale(&k.name),
        })
        .collect();
    json_payload(&AttrStatsWire {
        report: &report,
        promotion_candidates,
    })
}

/// The report, plus the verdicts upstream derives from it.
///
/// The verdicts are computed by `Report::promote_verdict` / `Report::index_scale` rather than
/// re-derived here, so the thresholds behind "promote this key" live in exactly one place. Go could
/// not call them: the report crosses as data, and a threshold copied to the other side of an FFI
/// boundary is a threshold that drifts.
#[derive(serde::Serialize)]
struct AttrStatsWire<'a> {
    #[serde(flatten)]
    report: &'a imbh_attrstats::Report,
    promotion_candidates: Vec<PromotionCandidateWire>,
}

/// One DB-wide, record-`attributes`-scoped key — exactly the keys a promote list may name — with
/// both verdicts. Ordered by how many rows a promoted column would actually populate, which is
/// upstream's own ordering.
#[derive(serde::Serialize)]
struct PromotionCandidateWire {
    name: String,
    rows_string: u64,
    est_bytes_per_row: f64,
    /// `yes` / `yes?` / `marginal` / `costly` / `no` / `-` — see `imbh_attrstats::promote_verdict`.
    promote: &'static str,
    /// The widest window width at which a segment index would still prune for this key (`"all"` when
    /// even the whole scan qualifies), or `null` when no rung does.
    index_scale: Option<String>,
}

#[derive(serde::Serialize)]
struct DurableWire {
    durable_lsn: Option<u64>,
}

async fn durable_through_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, _) = split_req(&req).ok_or_else(|| b"imbhgo: short request".to_vec())?;
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    let lsn = db.durable_through().await;
    json_payload(&DurableWire {
        durable_lsn: lsn.map(|l| l.get()),
    })
}

#[derive(serde::Deserialize, Default)]
struct ExportArgs {
    #[serde(default)]
    table: String,
    #[serde(default)]
    start: i64,
    #[serde(default)]
    end: i64,
}

async fn export_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (id, args): (u64, ExportArgs) = split_json_req(&req)?;
    let table = table_from_str(&args.table)
        .ok_or_else(|| format!("imbhgo: unknown table {:?}", args.table).into_bytes())?;
    let db = lookup_db(id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    // start==end==0 ⇒ the whole (half-open) time range; otherwise [start, end).
    let range = if args.start == 0 && args.end == 0 {
        imbh::TimeRange::all()
    } else {
        imbh::TimeRange::between(imbh::Timestamp(args.start), imbh::Timestamp(args.end))
    };
    // `export` takes `&Arc<Self>`; `db` is an `Arc<Db>`, so the method resolves by auto-ref.
    let bytes = db
        .export(table, range)
        .await
        .map_err(|e| e.to_string().into_bytes())?;
    Ok(Payload::Bytes(bytes))
}

/// Parse a stream request `[8-byte db id][8-byte query id][payload]` → `(db_id, query_id, payload)`.
fn split_stream_req(req: &[u8]) -> Option<(u64, u64, &[u8])> {
    if req.len() < 16 {
        return None;
    }
    let db_id = u64::from_le_bytes(req[..8].try_into().unwrap());
    let query_id = u64::from_le_bytes(req[8..16].try_into().unwrap());
    Some((db_id, query_id, &req[16..]))
}

async fn sql_stream_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return; // no query id to report against
    };
    let sql = match std::str::from_utf8(payload) {
        Ok(s) => s,
        Err(_) => return store_query_error(query_id, "invalid UTF-8 in SQL"),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    let mut stream = match db.sql(sql).stream().await {
        Ok(s) => s,
        Err(e) => return store_query_error(query_id, &e.to_string()), // plan/open error
    };
    while let Some(item) = stream.next().await {
        let batch = match item {
            Ok(b) => b,
            Err(e) => return store_query_error(query_id, &e.to_string()), // mid-stream scan error
        };
        match export_batch(batch) {
            Ok(payload) => {
                // Go closed the cursor (receiver dropped) → stop; dropping `stream` releases imbh's
                // pinned snapshot. Not an error — Go initiated it.
                if tx.send(payload).await.is_err() {
                    return;
                }
            }
            Err(e) => return store_query_error(query_id, &e),
        }
    }
    // Clean end: nothing stored, so Go's OP_QUERY_ERROR fetch returns empty.
}

// --- Typed queries (M1): native JSON query structs → imbh's typed builders → eager `*_batches`,
//     streamed out through the same FfiBatch handle path. -------------------------------------------

/// Send an already-collected `Vec<RecordBatch>` out as the stream's batches (typed queries collect
/// eagerly via `*_batches`, then stream). Mirrors `sql_stream_handler`'s send loop.
async fn stream_batches(
    query_id: u64,
    batches: Vec<imbh::arrow::record_batch::RecordBatch>,
    tx: &BatchSender,
) {
    for batch in batches {
        match export_batch(batch) {
            Ok(payload) => {
                if tx.send(payload).await.is_err() {
                    return; // Go closed the cursor
                }
            }
            Err(e) => return store_query_error(query_id, &e),
        }
    }
}

/// Wire form of a log query (mirrors the Go `LogQuery`). Absent/zero fields are unset.
#[derive(serde::Deserialize, Default)]
struct LogQueryWire {
    #[serde(default)]
    service: String,
    #[serde(default, rename = "match")]
    text: String,
    #[serde(default)]
    attr_eq: std::collections::HashMap<String, String>,
    #[serde(default)]
    start: i64,
    #[serde(default)]
    end: i64,
    #[serde(default)]
    limit: i64,
    #[serde(default)]
    backward: bool,
    #[serde(default)]
    trace_id: String,
    #[serde(default)]
    span_id: String,
    #[serde(default)]
    severity_at_least: i64,
    #[serde(default)]
    attr_exists: Vec<String>,
    #[serde(default)]
    attr_matches: std::collections::HashMap<String, String>,
    #[serde(default)]
    attr_in: std::collections::HashMap<String, Vec<String>>,
    #[serde(default)]
    attr_not_in: std::collections::HashMap<String, Vec<String>>,
    #[serde(default)]
    attr_gt: std::collections::HashMap<String, f64>,
    #[serde(default)]
    attr_ge: std::collections::HashMap<String, f64>,
    #[serde(default)]
    attr_lt: std::collections::HashMap<String, f64>,
    #[serde(default)]
    attr_le: std::collections::HashMap<String, f64>,
    #[serde(default)]
    attr_regex: std::collections::HashMap<String, String>,
    /// Strict lower bound on the *arrival* clock (`observed_time > t`), unix nanos; 0 = unset. A
    /// separate axis from `start`/`end`, which bound event time.
    #[serde(default)]
    observed_after: i64,
    /// Which time column `ORDER BY` uses: "" (= "time", the default) or "observed_time".
    #[serde(default)]
    order_by: String,
}

/// Build imbh's `LogQuery` from the wire form. Fallible only for `order_by`: an unrecognized axis is
/// rejected rather than silently defaulting to event time, because the whole point of asking for
/// `observed_time` is that event-time order is *wrong* for a tailer — a typo that quietly downgraded a
/// follow loop to the event clock would reintroduce exactly the missed-line bug the axis exists to fix.
fn build_log_query(w: LogQueryWire) -> Result<imbh::LogQuery, String> {
    let mut q = imbh::LogQuery::new();
    if !w.service.is_empty() {
        q = q.service(&w.service);
    }
    if !w.text.is_empty() {
        q = q.matches(&w.text);
    }
    for (k, v) in &w.attr_eq {
        q = q.attr_eq(k, v);
    }
    // Trace correlation: skip silently if the hex fails to parse (don't panic).
    if !w.trace_id.is_empty() && let Some(id) = imbh::TraceId::from_hex(&w.trace_id) {
        q = q.trace_id(id);
    }
    if !w.span_id.is_empty() && let Some(id) = imbh::SpanId::from_hex(&w.span_id) {
        q = q.span_id(id);
    }
    if w.severity_at_least > 0 {
        q = q.severity_at_least(imbh::SeverityNumber(w.severity_at_least as u8));
    }
    for k in &w.attr_exists {
        q = q.attr_exists(k);
    }
    for (k, v) in &w.attr_matches {
        q = q.attr_matches(k, v);
    }
    for (k, vs) in &w.attr_in {
        let refs: Vec<&str> = vs.iter().map(String::as_str).collect();
        q = q.attr_in(k, &refs);
    }
    for (k, vs) in &w.attr_not_in {
        let refs: Vec<&str> = vs.iter().map(String::as_str).collect();
        q = q.attr_not_in(k, &refs);
    }
    for (k, n) in &w.attr_gt {
        q = q.attr_gt(k, *n);
    }
    for (k, n) in &w.attr_ge {
        q = q.attr_ge(k, *n);
    }
    for (k, n) in &w.attr_lt {
        q = q.attr_lt(k, *n);
    }
    for (k, n) in &w.attr_le {
        q = q.attr_le(k, *n);
    }
    for (k, pat) in &w.attr_regex {
        q = q.attr_regex(k, pat);
    }
    if w.start != 0 || w.end != 0 {
        q = q.range(imbh::TimeRange {
            start: imbh::Timestamp(w.start),
            end: imbh::Timestamp(w.end),
        });
    }
    // Arrival bound: orthogonal to `range` above, and NULL-excluding by construction (a row with no
    // `observed_time` is not comparable to a watermark, so it is left out rather than replayed).
    if w.observed_after != 0 {
        q = q.observed_after(imbh::Timestamp(w.observed_after));
    }
    q = q.order_by(match w.order_by.as_str() {
        "" | "time" => imbh::LogOrder::Time,
        "observed_time" => imbh::LogOrder::ObservedTime,
        other => return Err(format!("unknown log order axis {other:?}")),
    });
    if w.limit > 0 {
        q = q.limit(w.limit as usize);
    }
    Ok(q.direction(if w.backward {
        imbh::Direction::Backward
    } else {
        imbh::Direction::Forward
    }))
}

async fn query_logs_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let w: LogQueryWire = match serde_json::from_slice(payload) {
        Ok(w) => w,
        Err(e) => return store_query_error(query_id, &format!("bad log query: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    let q = match build_log_query(w) {
        Ok(q) => q,
        Err(e) => return store_query_error(query_id, &format!("bad log query: {e}")),
    };
    // `query_batches` now returns just the batches (`query_batches_with_stats` keeps the QueryStats).
    match db.logs().query_batches(q).await {
        Ok(batches) => stream_batches(query_id, batches, &tx).await,
        Err(e) => store_query_error(query_id, &e.to_string()),
    }
}

/// Wire form of a paged log query: the log-query fields plus an opaque resume cursor. `after` is the
/// `next` token from a previous page (imbh's `PageCursor`, which serializes as a bare integer offset);
/// Go treats it as opaque and passes it back verbatim.
#[derive(serde::Deserialize, Default)]
struct LogPageWire {
    #[serde(flatten)]
    query: LogQueryWire,
    #[serde(default)]
    after: Option<serde_json::Value>,
}

/// Serde mirror of imbh's `QueryStats` (which is serde-gated; we keep an explicit wire so the JSON
/// field names are stable regardless of imbh's derive). `elapsed` (a `DurationNs`) becomes `elapsed_ns`.
#[derive(serde::Serialize)]
struct QueryStatsWire {
    segments_scanned: u64,
    segments_pruned: u64,
    rows_scanned: u64,
    rows_returned: u64,
    bytes_scanned: u64,
    elapsed_ns: u64,
    used_index: bool,
}

#[derive(serde::Serialize)]
struct LogPageMetaWire {
    /// Resume cursor for the next page: `Some` iff a full page was returned. Serialized as imbh's
    /// `PageCursor` format (a bare integer), which Go carries opaquely.
    next: Option<u64>,
    stats: QueryStatsWire,
}

/// Stash `{next, stats}` JSON for a paged log query, keyed by its query id, for `OP_LOG_PAGE_META`.
fn store_page_meta(query_id: u64, stats: &imbh::QueryStats, next: Option<u64>) {
    let wire = LogPageMetaWire {
        next,
        stats: QueryStatsWire {
            segments_scanned: stats.segments_scanned,
            segments_pruned: stats.segments_pruned,
            rows_scanned: stats.rows_scanned,
            rows_returned: stats.rows_returned,
            bytes_scanned: stats.bytes_scanned,
            elapsed_ns: stats.elapsed.0,
            used_index: stats.used_index,
        },
    };
    if let Ok(bytes) = serde_json::to_vec(&wire) {
        PAGE_META.lock().unwrap().insert(query_id, bytes);
    }
}

/// Byte-Call handler: return (and remove) a paged query's `{next, stats}` JSON; empty if none was
/// stashed (e.g. the query errored). Request = [8-byte query id]. Mirrors `query_error_handler`.
async fn log_page_meta_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    if req.len() < 8 {
        return Ok(Payload::Bytes(Vec::new()));
    }
    let query_id = u64::from_le_bytes(req[..8].try_into().unwrap());
    let meta = PAGE_META
        .lock()
        .unwrap()
        .remove(&query_id)
        .unwrap_or_default();
    Ok(Payload::Bytes(meta))
}

/// Byte-Call handler for [`OP_LOG_COUNT`]: decode the log-query wire, run `logs().count(filter)`, and
/// return the total as 8 little-endian bytes. Request = [8-byte db id][JSON log-query wire]. Errors
/// (bad JSON, unknown handle, engine error) come back as an `Err` byte string, which Go surfaces as an
/// `error` from `sable.CallCtx`.
async fn log_count_handler(req: Vec<u8>) -> Result<Payload, Vec<u8>> {
    let (db_id, body) = split_req(&req).ok_or_else(|| b"imbhgo: short request".to_vec())?;
    let w: LogQueryWire = serde_json::from_slice(body)
        .map_err(|e| format!("imbhgo: bad log count query: {e}").into_bytes())?;
    let db = lookup_db(db_id).ok_or_else(|| b"imbhgo: unknown db handle".to_vec())?;
    let q = build_log_query(w).map_err(|e| format!("imbhgo: bad log count query: {e}").into_bytes())?;
    let n = db
        .logs()
        .count(q)
        .await
        .map_err(|e| e.to_string().into_bytes())?;
    Ok(Payload::Bytes(n.to_le_bytes().to_vec()))
}

async fn query_log_page_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let w: LogPageWire = match serde_json::from_slice(payload) {
        Ok(w) => w,
        Err(e) => return store_query_error(query_id, &format!("bad log page query: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    let limit = w.query.limit;
    // Rows consumed before this page (imbh's PageCursor serializes as its inner usize / a bare number).
    let prev_offset: u64 = w.after.as_ref().and_then(|v| v.as_u64()).unwrap_or(0);
    let mut q = match build_log_query(w.query) {
        Ok(q) => q,
        Err(e) => return store_query_error(query_id, &format!("bad log page query: {e}")),
    };
    if let Some(tok) = w.after {
        match serde_json::from_value::<imbh::PageCursor>(tok) {
            Ok(c) => q = q.after(c),
            Err(e) => return store_query_error(query_id, &format!("bad page cursor: {e}")),
        }
    }
    match db.logs().query_batches_with_stats(q).await {
        Ok((batches, stats)) => {
            // imbh hands back a `next` cursor iff a full page was returned (rows_returned == limit),
            // pointing past the rows consumed (offset paging). We mirror that here since
            // `query_batches_with_stats` returns the stats but not the LogPage cursor. If imbh moves to
            // keyset paging (the docs flag this as possible), the cursor stops being an offset and this
            // derivation — plus the `after` round-trip above — must be revisited.
            let next = (limit > 0 && stats.rows_returned >= limit as u64)
                .then(|| prev_offset + stats.rows_returned);
            store_page_meta(query_id, &stats, next);
            stream_batches(query_id, batches, &tx).await;
        }
        Err(e) => store_query_error(query_id, &e.to_string()),
    }
}

/// Wire form of a metric range query (mirrors the Go `MetricQuery`).
#[derive(serde::Deserialize, Default)]
struct MetricQueryWire {
    #[serde(default)]
    metric: String,
    #[serde(default)]
    sum: bool, // false = gauge, true = sum
    #[serde(default)]
    step: i64, // nanoseconds
    #[serde(default)]
    start: i64,
    #[serde(default)]
    end: i64,
    #[serde(default)]
    group_by: Vec<String>,
}

fn build_metric_query(w: MetricQueryWire) -> imbh::MetricQuery {
    let mut q = if w.sum {
        imbh::MetricQuery::sum(&w.metric)
    } else {
        imbh::MetricQuery::gauge(&w.metric)
    };
    if w.step > 0 {
        q = q.step(std::time::Duration::from_nanos(w.step as u64));
    }
    if w.start != 0 || w.end != 0 {
        q = q.range(imbh::TimeRange {
            start: imbh::Timestamp(w.start),
            end: imbh::Timestamp(w.end),
        });
    }
    for k in &w.group_by {
        q = q.group_by(k);
    }
    q
}

/// Wire form of a span-metrics (RED) query (mirrors the Go `SpanMetricsQuery`).
#[derive(serde::Deserialize, Default)]
struct SpanMetricsQueryWire {
    #[serde(default)]
    service: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    group_by: Vec<String>,
    #[serde(default)]
    step: i64,
    #[serde(default)]
    start: i64,
    #[serde(default)]
    end: i64,
}

fn build_span_metrics_query(w: SpanMetricsQueryWire) -> imbh::SpanMetricsQuery {
    let mut q = imbh::SpanMetricsQuery::new();
    if !w.service.is_empty() {
        q = q.service(&w.service);
    }
    if !w.name.is_empty() {
        q = q.name(&w.name);
    }
    if !w.kind.is_empty() {
        q = q.kind(&w.kind);
    }
    if !w.status.is_empty() {
        q = q.status(&w.status);
    }
    for k in &w.group_by {
        q = q.group_by(k);
    }
    if w.step > 0 {
        q = q.step(std::time::Duration::from_nanos(w.step as u64));
    }
    if w.start != 0 || w.end != 0 {
        q = q.range(imbh::TimeRange {
            start: imbh::Timestamp(w.start),
            end: imbh::Timestamp(w.end),
        });
    }
    q
}

async fn query_span_metrics_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let w: SpanMetricsQueryWire = match serde_json::from_slice(payload) {
        Ok(w) => w,
        Err(e) => return store_query_error(query_id, &format!("bad span-metrics query: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    match db
        .traces()
        .span_metrics_batches(build_span_metrics_query(w))
        .await
    {
        Ok((batches, _stats)) => stream_batches(query_id, batches, &tx).await,
        Err(e) => store_query_error(query_id, &e.to_string()),
    }
}

async fn query_metrics_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let w: MetricQueryWire = match serde_json::from_slice(payload) {
        Ok(w) => w,
        Err(e) => return store_query_error(query_id, &format!("bad metric query: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    match db.metrics().range_batches(build_metric_query(w)).await {
        Ok((batches, _stats)) => stream_batches(query_id, batches, &tx).await,
        Err(e) => store_query_error(query_id, &e.to_string()),
    }
}

/// Instant metric query: `metrics().instant` yields a `Vector` (one `InstantSample` per series — the
/// last point of each range series). Map it onto ONE Arrow batch with the LGTM series-batch shape
/// (`labels`/`timestamp`/`value`) via the shared `series_batch` helper, stringifying each sample's
/// `(key, value)` label pairs through imbh's canonical JSON encoder (same form metric series use).
async fn metric_instant_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let w: MetricQueryWire = match serde_json::from_slice(payload) {
        Ok(w) => w,
        Err(e) => return store_query_error(query_id, &format!("bad metric query: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    let vector = match db.metrics().instant(build_metric_query(w)).await {
        Ok(v) => v,
        Err(e) => return store_query_error(query_id, &e.to_string()),
    };
    let mut labels = Vec::with_capacity(vector.0.len());
    let mut ts = Vec::with_capacity(vector.0.len());
    let mut vals = Vec::with_capacity(vector.0.len());
    for s in vector.0 {
        let pairs: Vec<(String, imbh::AnyValue)> = s
            .labels
            .into_iter()
            .map(|(k, v)| (k, imbh::AnyValue::Str(v)))
            .collect();
        labels.push(imbh_core::canonical_json_object(&pairs));
        ts.push(s.sample.time.0);
        vals.push(s.sample.value);
    }
    match series_batch(labels, ts, vals) {
        Ok(batch) => stream_batches(query_id, vec![batch], &tx).await,
        Err(e) => store_query_error(query_id, &e),
    }
}

// --- LGTM query languages (PromQL / LogQL / TraceQL) → Arrow. --------------------------------------
//
// imbh-lgtm parses the query text and executes it against imbh::Db, returning evaluated typed results
// (Vec<PromSeries>, …). We map those to Arrow record batches so LGTM results ride the same zero-copy
// path as SQL and the typed queries — one transport, decodable Go-side into series. (The evaluation
// still materializes in Rust first; an Arrow-native execute path in imbh-lgtm would remove this remap.)

/// A JSON request common to all three LGTM ops: the query text plus the evaluation window.
#[derive(serde::Deserialize, Default)]
struct LgtmRequest {
    #[serde(default)]
    query: String,
    #[serde(default)]
    start: i64,
    #[serde(default)]
    end: i64,
    #[serde(default)]
    step: i64,
    /// Max log lines for a bare LogQL selector (ignored by the other forms).
    #[serde(default)]
    limit: i64,
}

/// Build the long-format series batch: `labels` (Utf8 JSON) | `timestamp` (Int64 ns) | `value`
/// (Float64), one row per sample across all series.
fn series_batch(labels: Vec<String>, ts: Vec<i64>, vals: Vec<f64>) -> Result<RecordBatch, String> {
    let schema = std::sync::Arc::new(Schema::new(vec![
        Field::new("labels", DataType::Utf8, false),
        Field::new("timestamp", DataType::Int64, false),
        Field::new("value", DataType::Float64, false),
    ]));
    RecordBatch::try_new(
        schema,
        vec![
            std::sync::Arc::new(StringArray::from(labels)) as ArrayRef,
            std::sync::Arc::new(Int64Array::from(ts)),
            std::sync::Arc::new(Float64Array::from(vals)),
        ],
    )
    .map_err(|e| e.to_string())
}

/// Build a PromQL translation context by resolving every stored metric: query-name is the metric with
/// dots→underscores (Prometheus convention), storage-name is the original, kind from the catalog.
async fn promql_context(db: &std::sync::Arc<Db>) -> Result<TranslateContext, String> {
    let catalog = db.metrics().catalog().await.map_err(|e| e.to_string())?;
    let metrics = catalog
        .into_iter()
        .map(|m| {
            let kind = match m.kind.as_str() {
                "sum" => MetricKind::CumulativeCounter,
                "histogram" => MetricKind::CumulativeHistogram,
                _ => MetricKind::Gauge,
            };
            MetricResolution {
                query_name: m.metric.replace('.', "_"),
                storage_name: m.metric,
                kind,
            }
        })
        .collect();
    Ok(TranslateContext { metrics })
}

async fn promql_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let r: LgtmRequest = match serde_json::from_slice(payload) {
        Ok(r) => r,
        Err(e) => return store_query_error(query_id, &format!("bad promql request: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    let ctx = match promql_context(&db).await {
        Ok(c) => c,
        Err(e) => return store_query_error(query_id, &format!("promql: {e}")),
    };
    let translated = match translate_promql(&r.query, &ctx) {
        Ok(t) => t,
        Err(d) => return store_query_error(query_id, &format!("promql: {}", d.message)),
    };
    let ImbhQueryModel::Prom(expr) = translated.model else {
        return store_query_error(query_id, "promql: not a metric expression");
    };
    let range = EvalRange {
        start_ns: r.start,
        end_ns: r.end,
        step_ns: r.step.max(1) as u64,
        lookback_ns: 300_000_000_000,
    };
    match db
        .metrics()
        .execute_promql_batches(&expr, range, EvalLimits::default())
        .await
    {
        Ok(batch) => stream_batches(query_id, vec![batch], &tx).await,
        Err(e) => store_query_error(query_id, &format!("promql: {e}")),
    }
}

async fn logql_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let r: LgtmRequest = match serde_json::from_slice(payload) {
        Ok(r) => r,
        Err(e) => return store_query_error(query_id, &format!("bad logql request: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    let translated = match translate_logql(&r.query, &TranslateContext::default()) {
        Ok(t) => t,
        Err(d) => return store_query_error(query_id, &format!("logql: {}", d.message)),
    };
    // LogQL has two result shapes, mirroring Loki: a bare selector yields log LINES (`streams`), a
    // range aggregation yields a metric SERIES (`matrix`). Dispatch on the translated model.
    let expr = match translated.model {
        ImbhQueryModel::LogSelector(filter) => {
            // Lines: turn the LogQL filter into IMBH's native LogQuery and stream the log rows.
            let bounds = match FetchBounds::new(r.start, r.end) {
                Ok(b) => b,
                Err(e) => return store_query_error(query_id, &format!("logql: {e}")),
            };
            let request = LogFetchRequest {
                bounds,
                filter,
                max_entries: if r.limit > 0 { r.limit as usize } else { 1000 },
            };
            let schema = LogStreamSchema::service_only();
            let q = match lgtm_log_query(&request, &schema) {
                Ok(q) => q,
                Err(e) => return store_query_error(query_id, &format!("logql: {e}")),
            };
            return match db.logs().query_batches(q).await {
                Ok(batches) => stream_batches(query_id, batches, &tx).await,
                Err(e) => store_query_error(query_id, &e.to_string()),
            };
        }
        ImbhQueryModel::Log(expr) => expr,
        _ => return store_query_error(query_id, "logql: translator returned a non-log model"),
    };
    let range = EvalRange {
        start_ns: r.start,
        end_ns: r.end,
        step_ns: r.step.max(1) as u64,
        lookback_ns: 0,
    };
    let schema = LogStreamSchema::service_only();
    match db
        .logs()
        .execute_logql_batches(&expr, range, EvalLimits::default(), &schema)
        .await
    {
        Ok(batch) => stream_batches(query_id, vec![batch], &tx).await,
        Err(e) => store_query_error(query_id, &format!("logql: {e}")),
    }
}

async fn traceql_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let r: LgtmRequest = match serde_json::from_slice(payload) {
        Ok(r) => r,
        Err(e) => return store_query_error(query_id, &format!("bad traceql request: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    let translated = match translate_traceql(&r.query, &TranslateContext::default()) {
        Ok(t) => t,
        Err(d) => return store_query_error(query_id, &format!("traceql: {}", d.message)),
    };
    let ImbhQueryModel::Trace(expr) = translated.model else {
        return store_query_error(query_id, "traceql: not a spanset expression");
    };
    let bounds = match FetchBounds::new(r.start, r.end) {
        Ok(b) => b,
        Err(e) => return store_query_error(query_id, &format!("traceql: {e}")),
    };
    match db
        .traces()
        .execute_traceql_batches(&expr, bounds, EvalLimits::default())
        .await
    {
        Ok(batch) => stream_batches(query_id, vec![batch], &tx).await,
        Err(e) => store_query_error(query_id, &format!("traceql: {e}")),
    }
}

/// Request for [`OP_GET_TRACE`].
#[derive(serde::Deserialize, Default)]
struct GetTraceRequest {
    #[serde(default)]
    trace_id: String,
}

/// Fetch one trace's spans as Arrow (`traces().get_batches`) — the zero-copy counterpart to
/// `traces().get`, and the natural follow-up to a TraceQL match.
async fn get_trace_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let r: GetTraceRequest = match serde_json::from_slice(payload) {
        Ok(r) => r,
        Err(e) => return store_query_error(query_id, &format!("bad get-trace request: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    let Some(trace_id) = imbh::TraceId::from_hex(&r.trace_id) else {
        return store_query_error(
            query_id,
            &format!("invalid trace id {:?} (want 32 hex chars)", r.trace_id),
        );
    };
    match db.traces().get_batches(trace_id).await {
        Ok(batches) => stream_batches(query_id, batches, &tx).await,
        Err(e) => store_query_error(query_id, &e.to_string()),
    }
}

/// Request for [`OP_METRIC_POINTS`].
#[derive(serde::Deserialize, Default)]
struct MetricPointsWire {
    #[serde(default)]
    metric: String,
    /// "gauge" (default) | "sum" | "histogram".
    #[serde(default)]
    kind: String,
    /// Attribute equality filters (AND).
    #[serde(default)]
    filters: std::collections::HashMap<String, String>,
    #[serde(default)]
    start: i64,
    #[serde(default)]
    end: i64,
    #[serde(default)]
    limit: i64,
}

fn build_points_query(w: MetricPointsWire) -> imbh::MetricPointsQuery {
    let mut q = match w.kind.as_str() {
        "sum" => imbh::MetricPointsQuery::sum(w.metric.clone()),
        "histogram" => imbh::MetricPointsQuery::histogram(w.metric.clone()),
        _ => imbh::MetricPointsQuery::gauge(w.metric.clone()),
    };
    for (k, v) in &w.filters {
        q = q.filter(k.clone(), v.clone());
    }
    if w.start != 0 || w.end != 0 {
        q = q.range(imbh::TimeRange {
            start: imbh::Timestamp(w.start),
            end: imbh::Timestamp(w.end),
        });
    }
    if w.limit > 0 {
        q = q.limit(w.limit as usize);
    }
    q
}

/// Raw metric samples as Arrow — the unaggregated counterpart to the metric range query.
async fn metric_points_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let w: MetricPointsWire = match serde_json::from_slice(payload) {
        Ok(w) => w,
        Err(e) => return store_query_error(query_id, &format!("bad metric-points query: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    match db.metrics().points_batches(build_points_query(w)).await {
        Ok(batches) => stream_batches(query_id, batches, &tx).await,
        Err(e) => store_query_error(query_id, &e.to_string()),
    }
}

// --- Metadata discovery (read-only catalog surface). ------------------------------------------------
//
// Each handler calls one of imbh's async discovery APIs, maps the flat `Vec<T>` it returns onto a
// single Arrow `RecordBatch`, and streams that out through the same `stream_batches`/`export_batch`
// path as every other query. No range/window — these are catalog lookups.

/// Build a one-column `Utf8` batch (`values` as the sole non-null column named `col`). Used by the
/// single-string discovery results (attribute names, attribute values, metric series labels).
fn utf8_batch(col: &str, values: Vec<String>) -> Result<RecordBatch, String> {
    let schema = std::sync::Arc::new(Schema::new(vec![Field::new(col, DataType::Utf8, false)]));
    RecordBatch::try_new(
        schema,
        vec![std::sync::Arc::new(StringArray::from(values)) as ArrayRef],
    )
    .map_err(|e| e.to_string())
}

/// Request payload for [`OP_ATTR_VALUES`].
#[derive(serde::Deserialize, Default)]
struct AttrValuesRequest {
    #[serde(default)]
    key: String,
}

/// Request payload for [`OP_METRIC_SERIES`].
#[derive(serde::Deserialize, Default)]
struct MetricSeriesRequest {
    #[serde(default)]
    metric: String,
}

/// All distinct attribute/label keys → column `name`.
async fn attr_names_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, _payload)) = split_stream_req(&req) else {
        return;
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    match db.attrs().names().await {
        Ok(names) => match utf8_batch("name", names) {
            Ok(batch) => stream_batches(query_id, vec![batch], &tx).await,
            Err(e) => store_query_error(query_id, &e),
        },
        Err(e) => store_query_error(query_id, &e.to_string()),
    }
}

/// Distinct values for one attribute key → column `value`.
async fn attr_values_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let r: AttrValuesRequest = match serde_json::from_slice(payload) {
        Ok(r) => r,
        Err(e) => return store_query_error(query_id, &format!("bad attr-values request: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    match db.attrs().values(&r.key).await {
        Ok(values) => match utf8_batch("value", values) {
            Ok(batch) => stream_batches(query_id, vec![batch], &tx).await,
            Err(e) => store_query_error(query_id, &e),
        },
        Err(e) => store_query_error(query_id, &e.to_string()),
    }
}

/// The metric catalog → columns `metric`, `unit`, `temporality` (null when None), `kind`.
async fn metric_catalog_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, _payload)) = split_stream_req(&req) else {
        return;
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    let catalog = match db.metrics().catalog().await {
        Ok(c) => c,
        Err(e) => return store_query_error(query_id, &e.to_string()),
    };
    let mut metrics = Vec::with_capacity(catalog.len());
    let mut units = Vec::with_capacity(catalog.len());
    let mut temporalities: Vec<Option<String>> = Vec::with_capacity(catalog.len());
    let mut kinds = Vec::with_capacity(catalog.len());
    for m in catalog {
        metrics.push(m.metric);
        units.push(m.unit);
        temporalities.push(m.temporality);
        kinds.push(m.kind);
    }
    let schema = std::sync::Arc::new(Schema::new(vec![
        Field::new("metric", DataType::Utf8, false),
        Field::new("unit", DataType::Utf8, false),
        Field::new("temporality", DataType::Utf8, true),
        Field::new("kind", DataType::Utf8, false),
    ]));
    let batch = match RecordBatch::try_new(
        schema,
        vec![
            std::sync::Arc::new(StringArray::from(metrics)) as ArrayRef,
            std::sync::Arc::new(StringArray::from(units)),
            std::sync::Arc::new(StringArray::from(temporalities)),
            std::sync::Arc::new(StringArray::from(kinds)),
        ],
    ) {
        Ok(b) => b,
        Err(e) => return store_query_error(query_id, &e.to_string()),
    };
    stream_batches(query_id, vec![batch], &tx).await;
}

/// The distinct label sets carrying a metric → column `labels`, one canonical-JSON string per series.
async fn metric_series_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let r: MetricSeriesRequest = match serde_json::from_slice(payload) {
        Ok(r) => r,
        Err(e) => return store_query_error(query_id, &format!("bad metric-series request: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    match db.metrics().series(&r.metric).await {
        Ok(series) => {
            // Render each `Attributes` back to its canonical JSON via imbh's shared encoder (the same
            // byte-identical form `series` parsed the label set from), not a hand-rolled formatter.
            let labels: Vec<String> = series
                .iter()
                .map(|a| {
                    let pairs: Vec<(String, imbh::AnyValue)> =
                        a.iter().map(|(k, v)| (k.to_owned(), v.clone())).collect();
                    imbh_core::canonical_json_object(&pairs)
                })
                .collect();
            match utf8_batch("labels", labels) {
                Ok(batch) => stream_batches(query_id, vec![batch], &tx).await,
                Err(e) => store_query_error(query_id, &e),
            }
        }
        Err(e) => store_query_error(query_id, &e.to_string()),
    }
}

/// The distinct label dimensions of a metric → columns `label`, `value`, one row per (name, value)
/// pair. imbh answers `Vec<(String, Vec<String>)>` sorted by name with each value list sorted; the
/// flattening preserves that order, so Go can regroup by scanning runs of equal `label`.
async fn metric_dimensions_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let r: MetricSeriesRequest = match serde_json::from_slice(payload) {
        Ok(r) => r,
        Err(e) => return store_query_error(query_id, &format!("bad metric-dimensions request: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    let dims = match db.metrics().dimensions(&r.metric).await {
        Ok(d) => d,
        Err(e) => return store_query_error(query_id, &e.to_string()),
    };
    let mut labels = Vec::new();
    let mut values = Vec::new();
    for (label, vs) in dims {
        for v in vs {
            labels.push(label.clone());
            values.push(v);
        }
    }
    let schema = std::sync::Arc::new(Schema::new(vec![
        Field::new("label", DataType::Utf8, false),
        Field::new("value", DataType::Utf8, false),
    ]));
    let batch = match RecordBatch::try_new(
        schema,
        vec![
            std::sync::Arc::new(StringArray::from(labels)) as ArrayRef,
            std::sync::Arc::new(StringArray::from(values)),
        ],
    ) {
        Ok(b) => b,
        Err(e) => return store_query_error(query_id, &e.to_string()),
    };
    stream_batches(query_id, vec![batch], &tx).await;
}

/// All exemplars recorded for a metric → columns `time` (Int64), `value` (Float64), `trace_id`
/// (Utf8, null when the exemplar has none), `span_id` (Utf8, null likewise), `attributes` (Utf8).
async fn metric_exemplars_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let r: MetricSeriesRequest = match serde_json::from_slice(payload) {
        Ok(r) => r,
        Err(e) => return store_query_error(query_id, &format!("bad metric-exemplars request: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    let exemplars = match db.metrics().exemplars(&r.metric).await {
        Ok(e) => e,
        Err(e) => return store_query_error(query_id, &e.to_string()),
    };
    let mut times = Vec::with_capacity(exemplars.len());
    let mut values = Vec::with_capacity(exemplars.len());
    let mut trace_ids: Vec<Option<String>> = Vec::with_capacity(exemplars.len());
    let mut span_ids: Vec<Option<String>> = Vec::with_capacity(exemplars.len());
    let mut attributes = Vec::with_capacity(exemplars.len());
    for ex in exemplars {
        times.push(ex.time.0);
        values.push(ex.value);
        trace_ids.push(ex.trace_id.map(|t| t.to_hex()));
        span_ids.push(ex.span_id.map(|s| s.to_hex()));
        attributes.push(ex.attributes);
    }
    let schema = std::sync::Arc::new(Schema::new(vec![
        Field::new("time", DataType::Int64, false),
        Field::new("value", DataType::Float64, false),
        Field::new("trace_id", DataType::Utf8, true),
        Field::new("span_id", DataType::Utf8, true),
        Field::new("attributes", DataType::Utf8, false),
    ]));
    let batch = match RecordBatch::try_new(
        schema,
        vec![
            std::sync::Arc::new(Int64Array::from(times)) as ArrayRef,
            std::sync::Arc::new(Float64Array::from(values)),
            std::sync::Arc::new(StringArray::from(trace_ids)),
            std::sync::Arc::new(StringArray::from(span_ids)),
            std::sync::Arc::new(StringArray::from(attributes)),
        ],
    ) {
        Ok(b) => b,
        Err(e) => return store_query_error(query_id, &e.to_string()),
    };
    stream_batches(query_id, vec![batch], &tx).await;
}

/// Request payload for [`OP_LOG_VOLUME`]: the log-query wire (flattened) plus the bucket width and the
/// optional group-by keys. `volume` is `volume_by` with an empty `group_by`.
#[derive(serde::Deserialize, Default)]
struct LogVolumeRequest {
    #[serde(flatten)]
    filter: LogQueryWire,
    #[serde(default)]
    step_ns: i64,
    #[serde(default)]
    group_by: Vec<String>,
}

/// Log volume per (step-bucket, label set) → columns `bucket_time` (Int64), `labels` (canonical JSON
/// of the bucket's `(key, value)` pairs — `{}` when un-grouped), `count` (Int64).
async fn log_volume_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let r: LogVolumeRequest = match serde_json::from_slice(payload) {
        Ok(r) => r,
        Err(e) => return store_query_error(query_id, &format!("bad log-volume request: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    let step = std::time::Duration::from_nanos(r.step_ns.max(1) as u64);
    let group_refs: Vec<&str> = r.group_by.iter().map(String::as_str).collect();
    let filter = match build_log_query(r.filter) {
        Ok(q) => q,
        Err(e) => return store_query_error(query_id, &format!("bad log-volume request: {e}")),
    };
    let buckets = match db.logs().volume_by(filter, step, &group_refs).await
    {
        Ok(b) => b,
        Err(e) => return store_query_error(query_id, &e.to_string()),
    };
    let mut times = Vec::with_capacity(buckets.len());
    let mut labels = Vec::with_capacity(buckets.len());
    let mut counts = Vec::with_capacity(buckets.len());
    for b in buckets {
        times.push(b.time.0);
        // Canonicalize the string label pairs via imbh's shared encoder (keys sorted, byte-stable) —
        // the same form metric series use, so Go decodes one canonical label-set string per row.
        let pairs: Vec<(String, imbh::AnyValue)> = b
            .labels
            .into_iter()
            .map(|(k, v)| (k, imbh::AnyValue::Str(v)))
            .collect();
        labels.push(imbh_core::canonical_json_object(&pairs));
        counts.push(b.count as i64);
    }
    let schema = std::sync::Arc::new(Schema::new(vec![
        Field::new("bucket_time", DataType::Int64, false),
        Field::new("labels", DataType::Utf8, false),
        Field::new("count", DataType::Int64, false),
    ]));
    let batch = match RecordBatch::try_new(
        schema,
        vec![
            std::sync::Arc::new(Int64Array::from(times)) as ArrayRef,
            std::sync::Arc::new(StringArray::from(labels)),
            std::sync::Arc::new(Int64Array::from(counts)),
        ],
    ) {
        Ok(b) => b,
        Err(e) => return store_query_error(query_id, &e.to_string()),
    };
    stream_batches(query_id, vec![batch], &tx).await;
}

/// Wire form of a trace search query (mirrors the Go `TraceQuery`). All fields default so an empty
/// object is a valid "match everything" query; each is applied only when non-empty/non-zero.
#[derive(serde::Deserialize, Default)]
struct TraceQueryWire {
    #[serde(default)]
    service: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    min_duration_ns: i64,
    #[serde(default)]
    max_duration_ns: i64,
    #[serde(default)]
    attr_eq: std::collections::HashMap<String, String>,
    #[serde(default)]
    attr_exists: Vec<String>,
    #[serde(default)]
    attr_matches: std::collections::HashMap<String, String>,
    #[serde(default)]
    attr_in: std::collections::HashMap<String, Vec<String>>,
    #[serde(default)]
    attr_not_in: std::collections::HashMap<String, Vec<String>>,
    #[serde(default)]
    attr_gt: std::collections::HashMap<String, f64>,
    #[serde(default)]
    attr_ge: std::collections::HashMap<String, f64>,
    #[serde(default)]
    attr_lt: std::collections::HashMap<String, f64>,
    #[serde(default)]
    attr_le: std::collections::HashMap<String, f64>,
    #[serde(default)]
    attr_regex: std::collections::HashMap<String, String>,
    #[serde(default)]
    start: i64,
    #[serde(default)]
    end: i64,
    #[serde(default)]
    limit: i64,
}

fn build_trace_query(w: TraceQueryWire) -> imbh::TraceQuery {
    let mut q = imbh::TraceQuery::new();
    if !w.service.is_empty() {
        q = q.service(&w.service);
    }
    if !w.name.is_empty() {
        q = q.name(&w.name);
    }
    if !w.status.is_empty() {
        q = q.status(&w.status);
    }
    if !w.kind.is_empty() {
        q = q.kind(&w.kind);
    }
    if w.min_duration_ns > 0 {
        q = q.min_duration(std::time::Duration::from_nanos(w.min_duration_ns as u64));
    }
    if w.max_duration_ns > 0 {
        q = q.max_duration(std::time::Duration::from_nanos(w.max_duration_ns as u64));
    }
    for (k, v) in &w.attr_eq {
        q = q.attr_eq(k, v);
    }
    for k in &w.attr_exists {
        q = q.attr_exists(k);
    }
    for (k, v) in &w.attr_matches {
        q = q.attr_matches(k, v);
    }
    for (k, vs) in &w.attr_in {
        let refs: Vec<&str> = vs.iter().map(String::as_str).collect();
        q = q.attr_in(k, &refs);
    }
    for (k, vs) in &w.attr_not_in {
        let refs: Vec<&str> = vs.iter().map(String::as_str).collect();
        q = q.attr_not_in(k, &refs);
    }
    for (k, n) in &w.attr_gt {
        q = q.attr_gt(k, *n);
    }
    for (k, n) in &w.attr_ge {
        q = q.attr_ge(k, *n);
    }
    for (k, n) in &w.attr_lt {
        q = q.attr_lt(k, *n);
    }
    for (k, n) in &w.attr_le {
        q = q.attr_le(k, *n);
    }
    for (k, pat) in &w.attr_regex {
        q = q.attr_regex(k, pat);
    }
    if w.start != 0 || w.end != 0 {
        q = q.range(imbh::TimeRange {
            start: imbh::Timestamp(w.start),
            end: imbh::Timestamp(w.end),
        });
    }
    if w.limit > 0 {
        q = q.limit(w.limit as usize);
    }
    q
}

/// Trace search → one Arrow batch of trace summaries. Maps the upstream `Vec<TraceSummary>` (no Arrow
/// form exists upstream) onto columns `trace_id` (Utf8 hex), `root_service`/`root_name` (Utf8, SQL-NULL
/// when the root span carries none), `start_time`/`duration_ns`/`span_count` (Int64), `error` (Boolean).
/// An empty result still emits the empty-but-typed batch, matching the discovery handlers.
async fn trace_search_handler(req: Vec<u8>, tx: BatchSender) {
    let Some((db_id, query_id, payload)) = split_stream_req(&req) else {
        return;
    };
    let w: TraceQueryWire = match serde_json::from_slice(payload) {
        Ok(w) => w,
        Err(e) => return store_query_error(query_id, &format!("bad trace query: {e}")),
    };
    let Some(db) = lookup_db(db_id) else {
        return store_query_error(query_id, "unknown db handle");
    };
    let summaries = match db.traces().search(build_trace_query(w)).await {
        Ok(s) => s,
        Err(e) => return store_query_error(query_id, &e.to_string()),
    };
    let mut trace_ids = Vec::with_capacity(summaries.len());
    let mut root_services: Vec<Option<String>> = Vec::with_capacity(summaries.len());
    let mut root_names: Vec<Option<String>> = Vec::with_capacity(summaries.len());
    let mut start_times = Vec::with_capacity(summaries.len());
    let mut durations = Vec::with_capacity(summaries.len());
    let mut span_counts = Vec::with_capacity(summaries.len());
    let mut errors = Vec::with_capacity(summaries.len());
    for s in summaries {
        trace_ids.push(s.trace_id.to_hex());
        root_services.push(s.root_service);
        root_names.push(s.root_name);
        start_times.push(s.start_time.0);
        durations.push(s.duration_ns.0 as i64);
        span_counts.push(s.span_count as i64);
        errors.push(s.error);
    }
    let schema = std::sync::Arc::new(Schema::new(vec![
        Field::new("trace_id", DataType::Utf8, false),
        Field::new("root_service", DataType::Utf8, true),
        Field::new("root_name", DataType::Utf8, true),
        Field::new("start_time", DataType::Int64, false),
        Field::new("duration_ns", DataType::Int64, false),
        Field::new("span_count", DataType::Int64, false),
        Field::new("error", DataType::Boolean, false),
    ]));
    let batch = match RecordBatch::try_new(
        schema,
        vec![
            std::sync::Arc::new(StringArray::from(trace_ids)) as ArrayRef,
            std::sync::Arc::new(StringArray::from(root_services)),
            std::sync::Arc::new(StringArray::from(root_names)),
            std::sync::Arc::new(Int64Array::from(start_times)),
            std::sync::Arc::new(Int64Array::from(durations)),
            std::sync::Arc::new(Int64Array::from(span_counts)),
            std::sync::Arc::new(BooleanArray::from(errors)),
        ],
    ) {
        Ok(b) => b,
        Err(e) => return store_query_error(query_id, &e.to_string()),
    };
    stream_batches(query_id, vec![batch], &tx).await;
}

// --- Lifecycle FFI. ---------------------------------------------------------------------------------

/// Register handlers on sable. Idempotent; call once before any sable entry point.
#[unsafe(no_mangle)]
pub extern "C" fn imbhgo_init() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        sable::register_stream(OP_SQL, |req, tx| async move { sql_stream_handler(req, tx).await });
        sable::register(OP_INGEST_LOGS, |req| async move {
            ingest_handler(Signal::Logs, req).await
        });
        sable::register(OP_INGEST_TRACES, |req| async move {
            ingest_handler(Signal::Traces, req).await
        });
        sable::register(OP_INGEST_METRICS, |req| async move {
            ingest_handler(Signal::Metrics, req).await
        });
        sable::register(OP_FLUSH, |req| async move { flush_handler(req).await });
        sable::register(OP_QUERY_ERROR, |req| async move { query_error_handler(req).await });
        sable::register(OP_STATS, |req| async move { stats_handler(req).await });
        sable::register(OP_MAINTAIN, |req| async move { maintain_handler(req).await });
        sable::register(OP_COMPACT, |req| async move { compact_handler(req).await });
        sable::register(OP_COMPACT_BOUNDED, |req| async move {
            compact_bounded_handler(req).await
        });
        sable::register(OP_COMMIT_PENDING, |req| async move {
            commit_pending_handler(req).await
        });
        sable::register(OP_PROMOTE, |req| async move { promote_handler(req).await });
        sable::register(OP_SET_PROMOTE, |req| async move {
            set_promote_handler(req).await
        });
        sable::register(OP_RETENTION, |req| async move { retention_handler(req).await });
        sable::register(OP_ATTRIBUTE_STATS, |req| async move {
            attribute_stats_handler(req).await
        });
        sable::register(OP_SNAPSHOT, |req| async move { snapshot_handler(req).await });
        sable::register(OP_SEGMENTS, |req| async move { segments_handler(req).await });
        sable::register(OP_SEGMENT_FILES, |req| async move {
            segment_files_handler(req).await
        });
        sable::register(OP_DURABLE_THROUGH, |req| async move {
            durable_through_handler(req).await
        });
        sable::register(OP_EXPORT, |req| async move { export_handler(req).await });
        sable::register_stream(OP_LOG_PAGE, |req, tx| async move {
            query_log_page_handler(req, tx).await
        });
        sable::register(OP_LOG_PAGE_META, |req| async move {
            log_page_meta_handler(req).await
        });
        sable::register(OP_LOG_COUNT, |req| async move { log_count_handler(req).await });
        sable::register_stream(OP_QUERY_LOGS, |req, tx| async move {
            query_logs_handler(req, tx).await
        });
        sable::register_stream(OP_QUERY_METRICS, |req, tx| async move {
            query_metrics_handler(req, tx).await
        });
        sable::register_stream(OP_QUERY_SPAN_METRICS, |req, tx| async move {
            query_span_metrics_handler(req, tx).await
        });
        sable::register_stream(OP_PROMQL, |req, tx| async move { promql_handler(req, tx).await });
        sable::register_stream(OP_LOGQL, |req, tx| async move { logql_handler(req, tx).await });
        sable::register_stream(OP_TRACEQL, |req, tx| async move { traceql_handler(req, tx).await });
        sable::register_stream(OP_GET_TRACE, |req, tx| async move {
            get_trace_handler(req, tx).await
        });
        sable::register_stream(OP_METRIC_POINTS, |req, tx| async move {
            metric_points_handler(req, tx).await
        });
        sable::register_stream(OP_ATTR_NAMES, |req, tx| async move {
            attr_names_handler(req, tx).await
        });
        sable::register_stream(OP_ATTR_VALUES, |req, tx| async move {
            attr_values_handler(req, tx).await
        });
        sable::register_stream(OP_METRIC_CATALOG, |req, tx| async move {
            metric_catalog_handler(req, tx).await
        });
        sable::register_stream(OP_METRIC_SERIES, |req, tx| async move {
            metric_series_handler(req, tx).await
        });
        sable::register_stream(OP_METRIC_DIMENSIONS, |req, tx| async move {
            metric_dimensions_handler(req, tx).await
        });
        sable::register_stream(OP_METRIC_EXEMPLARS, |req, tx| async move {
            metric_exemplars_handler(req, tx).await
        });
        sable::register_stream(OP_LOG_VOLUME, |req, tx| async move {
            log_volume_handler(req, tx).await
        });
        sable::register_stream(OP_TRACE_SEARCH, |req, tx| async move {
            trace_search_handler(req, tx).await
        });
        sable::register_stream(OP_METRIC_INSTANT, |req, tx| async move {
            metric_instant_handler(req, tx).await
        });
    });
}

/// Open an ephemeral in-memory Db; returns its handle id (0 on error, with the cause recorded under
/// `err_id` — see [`store_direct_error`]).
#[unsafe(no_mangle)]
pub extern "C" fn imbhgo_open_memory(err_id: u64) -> u64 {
    match Db::in_memory().open() {
        Ok(db) => insert_db(db),
        Err(e) => store_direct_error(err_id, e),
    }
}

/// Open an on-disk Db at the UTF-8 path `[ptr,len)`; returns its handle id (0 on error, with the
/// cause recorded under `err_id` — see [`store_direct_error`]).
///
/// # Safety
/// `ptr` must point to at least `len` initialized bytes for the duration of the call (a valid UTF-8
/// path buffer owned by the caller). The bytes are only read, not retained past return.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn imbhgo_open(ptr: *const u8, len: usize, err_id: u64) -> u64 {
    let path = match std::str::from_utf8(unsafe { std::slice::from_raw_parts(ptr, len) }) {
        Ok(p) => p,
        Err(e) => return store_direct_error(err_id, format_args!("path is not valid UTF-8: {e}")),
    };
    match Db::builder(path).open() {
        Ok(db) => insert_db(db),
        Err(e) => store_direct_error(err_id, e),
    }
}

/// Open an existing on-disk Db **read-only** at the UTF-8 path `[ptr,len)`; returns its handle id
/// (0 on error). Takes no writer lock, so it coexists with the single writer and other readers
/// (imbh: `Db::open_read_only`). Rejected (→ 0) if the writer had its WAL off; use the options open
/// with `allow_stale_reads` to accept seal-interval freshness in that case.
///
/// # Safety
/// `ptr` must point to at least `len` initialized bytes for the duration of the call (a valid UTF-8
/// path buffer owned by the caller). The bytes are only read, not retained past return.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn imbhgo_open_read_only(ptr: *const u8, len: usize, err_id: u64) -> u64 {
    let path = match std::str::from_utf8(unsafe { std::slice::from_raw_parts(ptr, len) }) {
        Ok(p) => p,
        Err(e) => return store_direct_error(err_id, format_args!("path is not valid UTF-8: {e}")),
    };
    match Db::open_read_only(path) {
        Ok(db) => insert_db(db),
        Err(e) => store_direct_error(err_id, e),
    }
}

/// Open a Db with builder options serialized as JSON at `[ptr,len)` (see `DbOptionsWire` for the
/// fields; `path` is required). Returns its handle id (0 on error). Maps the JSON onto imbh's
/// `DbBuilder` setters. The host-runtime option variants (`Maintenance::Runtime`, `Ingest::Async`),
/// which carry a tokio `Handle`, are intentionally not exposed — they need explicit runtime wiring.
/// A malformed `flush` or `duplicates` spec fails the open (see `build_db`); every other tag falls
/// back to the default.
///
/// # Safety
/// `ptr` must point to at least `len` initialized bytes for the duration of the call (a valid UTF-8
/// JSON buffer owned by the caller). The bytes are only read, not retained past return.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn imbhgo_open_opts(ptr: *const u8, len: usize, err_id: u64) -> u64 {
    let json = unsafe { std::slice::from_raw_parts(ptr, len) };
    let w: DbOptionsWire = match serde_json::from_slice(json) {
        Ok(w) => w,
        Err(e) => return store_direct_error(err_id, format_args!("bad options JSON: {e}")),
    };
    match build_db(w) {
        Ok(db) => insert_db(db),
        Err(e) => store_direct_error(err_id, e),
    }
}

/// JSON wire for `imbhgo_open_opts`: a flat mirror of the `DbBuilder` setters. Absent/zero/empty
/// fields leave imbh's default in place. `compression`/`wal_mode`/`refresh` are string tags
/// (unrecognized values are ignored, keeping the default); `flush` and `duplicates` are spec strings
/// parsed by imbh, where a malformed value is an error rather than a silent fallback.
#[derive(serde::Deserialize, Default)]
struct DbOptionsWire {
    #[serde(default)]
    path: String,
    #[serde(default)]
    read_only: bool,
    #[serde(default)]
    allow_stale_reads: bool,
    #[serde(default)]
    memory_budget_bytes: u64,
    #[serde(default)]
    compression: String, // "none" | "lz4" | "zstd"
    #[serde(default)]
    zstd_level: i32,
    #[serde(default)]
    wal_mode: String, // "off" | "always" | "interval"
    #[serde(default)]
    wal_interval_ns: i64,
    #[serde(default)]
    retention_days: u64,
    #[serde(default)]
    max_disk_bytes: u64,
    #[serde(default)]
    reset_retention: bool,
    #[serde(default)]
    refresh: String, // "onquery" | "manual" | "ttl"
    #[serde(default)]
    refresh_ttl_ns: i64,
    #[serde(default)]
    maintenance_background_ns: i64,
    #[serde(default)]
    flush: String, // imbh FlushPolicy spec, e.g. "interval=5s,wal=64MiB" or "manual"
    #[serde(default)]
    duplicates: String, // imbh Duplicates spec: "error_on_read" | "last_wins" | "reject[,recent=N]"
    #[serde(default)]
    promote_keys: Vec<String>,
    #[serde(default)]
    reset_promote: bool,
}

/// Build and open a Db from `DbOptionsWire`, applying only the options the caller set.
fn build_db(w: DbOptionsWire) -> imbh::Result<Arc<Db>> {
    let mut b = Db::builder(&w.path);
    if w.read_only {
        b = b.access(imbh::Access::ReadOnly);
    }
    if w.allow_stale_reads {
        b = b.allow_stale_reads();
    }
    if w.memory_budget_bytes > 0 {
        b = b.memory_budget(imbh::MemoryBudget::total(w.memory_budget_bytes as usize));
    }
    match w.compression.as_str() {
        "none" => b = b.compression(imbh::Compression::None),
        "lz4" => b = b.compression(imbh::Compression::Lz4),
        "zstd" => b = b.compression(imbh::Compression::Zstd(w.zstd_level)),
        _ => {}
    }
    match w.wal_mode.as_str() {
        "off" => b = b.wal(imbh::WalMode::Off),
        "always" => b = b.wal(imbh::WalMode::Always),
        "interval" => {
            b = b.wal(imbh::WalMode::Interval(std::time::Duration::from_nanos(
                w.wal_interval_ns as u64,
            )))
        }
        _ => {}
    }
    // Since imbh 0.8.0 the retention policy is durable database state, so *not* calling this setter
    // inherits the policy the database already carries rather than resetting it to keep-everything.
    // That is the right reading of an unset option — a second handle on one directory must not
    // silently disagree about when data is deleted — but it also means an omitted field can no longer
    // express "clear it", which is what `reset_retention` is for.
    if w.reset_retention {
        b = b.retention(imbh::Retention::none());
    } else if w.retention_days > 0 || w.max_disk_bytes > 0 {
        let mut r = if w.retention_days > 0 {
            imbh::Retention::days(w.retention_days)
        } else {
            imbh::Retention::none()
        };
        if w.max_disk_bytes > 0 {
            r = r.max_disk_bytes(w.max_disk_bytes);
        }
        b = b.retention(r);
    }
    match w.refresh.as_str() {
        "onquery" => b = b.refresh(imbh::Refresh::OnQuery),
        "manual" => b = b.refresh(imbh::Refresh::Manual),
        "ttl" => {
            b = b.refresh(imbh::Refresh::Ttl(std::time::Duration::from_nanos(
                w.refresh_ttl_ns as u64,
            )))
        }
        _ => {}
    }
    if w.maintenance_background_ns > 0 {
        b = b.maintenance(imbh::Maintenance::Background(std::time::Duration::from_nanos(
            w.maintenance_background_ns as u64,
        )));
    }
    // Only set a policy when the caller spelled one: leaving `DbBuilder::flush` unset is *not* the
    // same as setting `FlushPolicy::default()`. Unset resolves to `default().or_interval(maintenance
    // interval)` (the historical "seal on the maintenance tick" behavior); an explicit default has no
    // periodic trigger at all. A malformed spec fails the open rather than silently running a
    // different cadence — `FlushPolicy: FromStr` errors with `imbh::Error`, so `?` carries the reason
    // out through the open-error slot.
    if !w.flush.trim().is_empty() {
        b = b.flush(w.flush.parse::<imbh::FlushPolicy>()?);
    }
    // imbh 0.5.0's duplicate-timestamp policy. Unlike `flush`, unset and an explicit default are the
    // same thing here (`Duplicates::ErrorOnRead`, what the builder already holds), so the guard only
    // avoids a pointless parse. A malformed spec still fails the open rather than silently running a
    // policy the caller did not ask for — `Duplicates: FromStr` errors with `imbh::Error`, so `?`
    // carries the reason out through the open-error slot.
    if !w.duplicates.trim().is_empty() {
        b = b.duplicates(w.duplicates.parse::<imbh::Duplicates>()?);
    }
    // Same shape as `retention` above, and the same 0.8.0 change: the promoted key set is durable
    // state, so omitting the setter inherits the database's set instead of demoting everything. An
    // explicitly empty `Promote` still demotes, which is what `reset_promote` sends — and on a
    // read-only handle imbh ignores both, adopting the durable set, since a reader that disagreed
    // with the writer about the column layout would be reading the same segments a different way.
    if w.reset_promote {
        b = b.promote(imbh::Promote::default());
    } else if !w.promote_keys.is_empty() {
        b = b.promote(imbh::Promote::new(w.promote_keys.clone()));
    }
    b.open()
}

/// Close a Db handle: run imbh's clean shutdown, then drop the registry's reference. Returns `1` if
/// the shutdown was clean and `0` if it reported an error, whose message is stashed under `err_id`
/// for Go to fetch through `OP_QUERY_ERROR` (see [`store_direct_error`] for the convention). Unknown
/// ids report success, so closing twice is harmless (`Db::close` is idempotent, and the second call
/// finds no entry).
///
/// The handle leaves the registry either way: an errored shutdown is still a shutdown, so there is no
/// "half-open" state a caller could retry against, and the id is dead on return regardless.
///
/// This used to be the `remove` alone, which is **not** a close: `imbh::Db` has no `Drop` impl, so
/// dropping the last `Arc` skips everything `Db::close()` exists to do — draining the async-ingest
/// worker, **joining the background maintenance thread**, the final `seal()`, and `commit_pending()`.
/// Two consequences, one visible and one not:
///
///   * A `Close()` on a durable database gave no guarantee the buffer had been sealed. Nothing was
///     lost (the WAL replays on the next open), but the on-disk state after a clean shutdown was
///     whatever the last scheduled seal happened to leave.
///   * `Close()` returned while the maintenance thread was still running. That thread holds the WAL
///     and segment files it is mid-seal on, and on Windows an open handle blocks `unlink`, so a test
///     that removes its temp directory right after `Close()` fails with "The directory is not
///     empty" — which is how this surfaced (a flaky `gate windows/amd64`, invisible on Linux, where
///     unlinking an open file is legal). `Db::close()` joins the thread, so on return there is no
///     imbh-owned thread left touching the directory.
///
/// Blocking here is safe and deliberate. `Db::close()` is async, so it runs on the owned
/// current-thread runtime `blocking()` supplies — which requires *not* being inside an async runtime,
/// and is satisfied because Go calls this straight through cgo rather than from a sable handler.
/// The join it performs is of an OS thread (`Maintenance::Background` is the only variant this
/// binding ever builds; `Maintenance::Runtime` is deliberately unsupported), so there is no task to
/// await on a runtime we are blocking.
///
/// A failed shutdown is a reporting matter, not a durability one: the rows stay in the WAL for the
/// next open to replay — the same state a crash would have left, and how imbh itself treats a
/// `commit_pending` failure at close. It used to be silent, because Go's `Close()` returned nothing;
/// Go's signature is now `Close() error` and this reports through `err_id`.
#[unsafe(no_mangle)]
pub extern "C" fn imbhgo_close(id: u64, err_id: u64) -> u64 {
    // Take the handle out of the registry *before* closing, so the (potentially slow) seal does not
    // hold the map lock against every other op's `lookup_db`.
    let db = DBS.lock().unwrap().remove(&id);
    let Some(db) = db else {
        return 1;
    };
    match db.blocking().close() {
        Ok(()) => 1,
        Err(e) => store_direct_error(err_id, e),
    }
}
