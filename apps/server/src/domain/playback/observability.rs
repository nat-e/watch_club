//! What playback reports: how long players wait for their segments, and how many ffmpeg runs are
//! going. `docs/observability.md` lists both for the hosts that collect them.

use std::{sync::LazyLock, time::Duration};

use opentelemetry::{
    KeyValue, global,
    metrics::{Histogram, UpDownCounter},
};

/// How long a request for a segment waited, by what the stream makes and where the segment came
/// from: are segments ready before players need them?
static SEGMENT_WAIT: LazyLock<Histogram<f64>> = LazyLock::new(|| {
    global::meter(env!("CARGO_PKG_NAME"))
        .f64_histogram("playback.segment.wait_duration")
        .with_description("How long a player waited for a segment of a stream")
        .with_unit("s")
        .build()
});

/// The ffmpeg runs making segments right now, by what their stream makes: how much of the server
/// playback is using.
static RUNS: LazyLock<UpDownCounter<i64>> = LazyLock::new(|| {
    global::meter(env!("CARGO_PKG_NAME"))
        .i64_up_down_counter("playback.runs")
        .with_description("The ffmpeg runs making segments right now")
        .build()
});

/// What a stream makes, which its traces and metrics name: the Media File's own video, the video
/// re-encoded in H.264, one of its Audio Tracks, or one of its Text Track Choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StreamKind {
    Original,
    Encoded,
    Audio,
    Subtitles,
}

impl StreamKind {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Encoded => "encoded",
            Self::Audio => "audio",
            Self::Subtitles => "subtitles",
        }
    }

    /// Returns what its traces and metrics are grouped by.
    fn attributes(self) -> [KeyValue; 1] {
        [KeyValue::new("playback.stream.kind", self.name())]
    }
}

/// Where a segment came from: the cache folder, or the run that had to make it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SegmentSource {
    Cache,
    Run,
}

impl SegmentSource {
    const fn name(self) -> &'static str {
        match self {
            Self::Cache => "cache",
            Self::Run => "run",
        }
    }
}

/// Records how long a player waited for a segment.
pub(super) fn segment_served(kind: StreamKind, source: SegmentSource, waited: Duration) {
    SEGMENT_WAIT.record(
        waited.as_secs_f64(),
        &[
            KeyValue::new("playback.stream.kind", kind.name()),
            KeyValue::new("playback.segment.source", source.name()),
        ],
    );
}

pub(super) fn run_started(kind: StreamKind) {
    RUNS.add(1, &kind.attributes());
}

pub(super) fn run_ended(kind: StreamKind) {
    RUNS.add(-1, &kind.attributes());
}
