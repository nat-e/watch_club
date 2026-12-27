//! Conversions between units of time.

use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

/// Returns a duration in minutes in seconds, or `i32::MAX` for one too long to fit.
pub(crate) fn minutes_to_seconds(minutes: i32) -> i32 {
    minutes.saturating_mul(60)
}

/// Reads a number of seconds, such as a position in a video, and refuses a negative or an endless
/// one. For serde's `deserialize_with`.
pub(crate) fn deserialize_seconds<'de, D>(deserializer: D) -> Result<Duration, D::Error>
where
    D: Deserializer<'de>,
{
    let seconds = f64::deserialize(deserializer)?;
    Duration::try_from_secs_f64(seconds).map_err(D::Error::custom)
}

/// Writes a duration as the number of seconds that `deserialize_seconds` reads. For serde's
/// `serialize_with`.
pub(crate) fn serialize_seconds<S>(duration: &Duration, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_f64(duration.as_secs_f64())
}

/// Does what `serialize_seconds` does, for a duration that can be missing.
#[expect(clippy::ref_option, reason = "serde passes a reference to the field")]
pub(crate) fn serialize_optional_seconds<S>(
    duration: &Option<Duration>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    duration.map(|it| it.as_secs_f64()).serialize(serializer)
}

/// Does what `deserialize_seconds` does, for a number of seconds that can be null. With serde's
/// `default`, it can be left out too.
pub(crate) fn deserialize_optional_seconds<'de, D>(
    deserializer: D,
) -> Result<Option<Duration>, D::Error>
where
    D: Deserializer<'de>,
{
    let seconds = Option::<f64>::deserialize(deserializer)?;
    seconds
        .map(Duration::try_from_secs_f64)
        .transpose()
        .map_err(D::Error::custom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minutes_to_seconds_multiplies_by_60_up_to_the_largest_i32() {
        assert_eq!(minutes_to_seconds(122), 7_320);
        assert_eq!(minutes_to_seconds(i32::MAX), i32::MAX);
    }
}
