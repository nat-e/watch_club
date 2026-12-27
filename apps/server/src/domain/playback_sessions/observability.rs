//! What casting reports: how far each cast gets. `docs/observability.md` lists it for the hosts that
//! collect it.

use std::sync::LazyLock;

use opentelemetry::{KeyValue, global, metrics::Counter};

/// The casts, by how far they got: do TVs reach the Instance?
static CASTS: LazyLock<Counter<u64>> = LazyLock::new(|| {
    global::meter(env!("CARGO_PKG_NAME"))
        .u64_counter("playback_sessions.casts")
        .with_description("The casts to TVs, by how far they got")
        .build()
});

/// A step in the life of a cast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CastStep {
    /// A Player got a token for a TV. Many of these without `Joined` mean that TVs can't reach the
    /// Instance
    Started,
    /// The TV took over from the Player
    Joined,
    /// The TV connected again, such as after it lost its connection
    Rejoined,
    /// The TV came too late, or another Screen has the session
    Refused,
    /// The TV disconnected, whether it stopped or lost its connection
    Left,
}

impl CastStep {
    const fn name(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::Joined => "joined",
            Self::Rejoined => "rejoined",
            Self::Refused => "refused",
            Self::Left => "left",
        }
    }
}

/// Counts that a cast got to this step.
pub(super) fn cast_stepped(step: CastStep) {
    CASTS.add(1, &[KeyValue::new("cast.step", step.name())]);
}
