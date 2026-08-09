package imbhgo

import (
	"context"
	"testing"

	colmetricspb "go.opentelemetry.io/proto/otlp/collector/metrics/v1"
	commonpb "go.opentelemetry.io/proto/otlp/common/v1"
	metricspb "go.opentelemetry.io/proto/otlp/metrics/v1"
	"google.golang.org/protobuf/proto"
)

// makeHistogramRequestWithAttrs is makeHistogramRequest with a data-point attribute, which is what
// the kind-agnostic half of MetricDimensions needs: a histogram carrying a label axis.
func makeHistogramRequestWithAttrs(t *testing.T, service, metric, attrKey, attrVal string, bounds []float64, counts []uint64) []byte {
	t.Helper()
	var total uint64
	for _, c := range counts {
		total += c
	}
	dp := &metricspb.HistogramDataPoint{
		TimeUnixNano:   1_700_000_000_000_000_000,
		Count:          total,
		Sum:            proto.Float64(1.0),
		BucketCounts:   counts,
		ExplicitBounds: bounds,
		Attributes: []*commonpb.KeyValue{{
			Key:   attrKey,
			Value: &commonpb.AnyValue{Value: &commonpb.AnyValue_StringValue{StringValue: attrVal}},
		}},
	}
	req := &colmetricspb.ExportMetricsServiceRequest{ResourceMetrics: []*metricspb.ResourceMetrics{{
		Resource: serviceResource(service),
		ScopeMetrics: []*metricspb.ScopeMetrics{{Metrics: []*metricspb.Metric{{
			Name: metric,
			Data: &metricspb.Metric_Histogram{Histogram: &metricspb.Histogram{
				DataPoints:             []*metricspb.HistogramDataPoint{dp},
				AggregationTemporality: metricspb.AggregationTemporality_AGGREGATION_TEMPORALITY_CUMULATIVE,
			}},
		}}}},
	}}}
	b, err := proto.Marshal(req)
	if err != nil {
		t.Fatalf("marshal histogram: %v", err)
	}
	return b
}

// dimensionValues finds one named axis in a MetricDimensions result.
func dimensionValues(dims []MetricDimension, name string) ([]string, bool) {
	for _, d := range dims {
		if d.Name == name {
			return d.Values, true
		}
	}
	return nil, false
}

// TestMetricDimensionsGauge covers the ordinary case: the label axes of a gauge, each with its
// distinct values, plus the promoted service column surfacing under the "service" key — the axis
// MetricSeries deliberately leaves out.
func TestMetricDimensionsGauge(t *testing.T) {
	db, err := OpenInMemory()
	if err != nil {
		t.Fatalf("OpenInMemory: %v", err)
	}
	defer db.Close()
	base := int64(1_700_000_000_000_000_000)
	if _, err := db.IngestOTLPMetrics(makeGaugeRequestWithAttrs(t, "web", "cpu.util", "host", "node-a", []float64{0.1, 0.2}, base)); err != nil {
		t.Fatalf("ingest node-a: %v", err)
	}
	if _, err := db.IngestOTLPMetrics(makeGaugeRequestWithAttrs(t, "web", "cpu.util", "host", "node-b", []float64{0.3}, base)); err != nil {
		t.Fatalf("ingest node-b: %v", err)
	}

	dims, err := db.MetricDimensions(context.Background(), "cpu.util")
	if err != nil {
		t.Fatalf("MetricDimensions: %v", err)
	}

	hosts, ok := dimensionValues(dims, "host")
	if !ok {
		t.Fatalf("MetricDimensions missing the host axis; got %+v", dims)
	}
	// Distinct and sorted: node-a was ingested on two data points and must appear once.
	if len(hosts) != 2 || hosts[0] != "node-a" || hosts[1] != "node-b" {
		t.Errorf("host values = %v, want [node-a node-b]", hosts)
	}
	svc, ok := dimensionValues(dims, "service")
	if !ok {
		t.Fatalf("MetricDimensions missing the service axis; got %+v", dims)
	}
	if len(svc) != 1 || svc[0] != "web" {
		t.Errorf("service values = %v, want [web]", svc)
	}

	// Sorted by name, one entry per name — the regrouping scan depends on equal labels arriving in
	// one run, so a duplicate name would mean the wire order broke.
	seen := make(map[string]bool, len(dims))
	for i, d := range dims {
		if seen[d.Name] {
			t.Errorf("duplicate axis %q in %+v", d.Name, dims)
		}
		seen[d.Name] = true
		if i > 0 && dims[i-1].Name > d.Name {
			t.Errorf("axes not sorted by name at %d: %+v", i, dims)
		}
		if len(d.Values) == 0 {
			t.Errorf("axis %q has no values, which the flat wire cannot represent: %+v", d.Name, dims)
		}
	}
}

// TestMetricDimensionsHistogram is the reason this op exists. PromQL cannot select a cumulative
// histogram bare — its buckets are reachable only through histogram_quantile — so a caller cannot
// discover a histogram's label axes by evaluating a selector the way it can for a gauge. Dimensions
// is kind-agnostic and answers for it anyway.
func TestMetricDimensionsHistogram(t *testing.T) {
	db, err := OpenInMemory()
	if err != nil {
		t.Fatalf("OpenInMemory: %v", err)
	}
	defer db.Close()
	if _, err := db.IngestOTLPMetrics(makeHistogramRequestWithAttrs(t, "api", "latency", "route", "/orders", []float64{1, 5}, []uint64{1, 2, 3})); err != nil {
		t.Fatalf("ingest histogram: %v", err)
	}

	dims, err := db.MetricDimensions(context.Background(), "latency")
	if err != nil {
		t.Fatalf("MetricDimensions: %v", err)
	}
	routes, ok := dimensionValues(dims, "route")
	if !ok {
		t.Fatalf("MetricDimensions missing the route axis of a histogram; got %+v", dims)
	}
	if len(routes) != 1 || routes[0] != "/orders" {
		t.Errorf("route values = %v, want [/orders]", routes)
	}
	if svc, ok := dimensionValues(dims, "service"); !ok || len(svc) != 1 || svc[0] != "api" {
		t.Errorf("service axis = %v (present=%v), want [api]", svc, ok)
	}
}

// TestMetricDimensionsUnknownMetric asserts a metric nothing was ingested for is an empty result
// rather than an error — the same shape the other discovery lookups answer with.
func TestMetricDimensionsUnknownMetric(t *testing.T) {
	db, err := OpenInMemory()
	if err != nil {
		t.Fatalf("OpenInMemory: %v", err)
	}
	defer db.Close()
	dims, err := db.MetricDimensions(context.Background(), "nope.not.here")
	if err != nil {
		t.Fatalf("MetricDimensions: %v", err)
	}
	if len(dims) != 0 {
		t.Errorf("MetricDimensions on an unknown metric = %+v, want empty", dims)
	}
}
