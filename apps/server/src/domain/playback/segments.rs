//! Where a Media File's video is cut into segments, which every one of its streams shares, so that
//! players can switch Quality and audio at any segment. Subtitles are cut into 2-minute segments
//! of their own, which Apple allows: text needs no Keyframe.

use std::{ops::Range, time::Duration};

use crate::domain::library::tracks::Keyframe;

/// How long a segment lasts, before the next Keyframe rounds it up. Apple asks for about 6 seconds
const TARGET_SEGMENT_SECONDS: f64 = 6.0;

/// How much of the video one ffmpeg run makes, and how long a subtitle segment lasts
const RUN_SECONDS: f64 = 120.0;

/// How short the last subtitle segment can be before it goes into the one before it, in seconds:
/// a film whose length is a whole number of those 2 minutes would otherwise end on a segment of a
/// few hundredths of a second
const SHORTEST_SUBTITLE_SECONDS: f64 = 5.0;

/// Where a Media File's video is cut: it starts on its first Keyframe, and each segment after that
/// on the first Keyframe at or after a multiple of 6 seconds, so that every run cuts it the same
/// way and the playlists list every segment before any exists.
///
/// Cuts are Keyframes, never times between them: ffmpeg counts the cuts of a run from the frame it
/// starts reading, so a run that started between two Keyframes would cut elsewhere than the
/// playlists say.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Segments {
    /// When each segment starts, in seconds from the video's first frame, in order
    starts: Vec<f64>,
    /// When the last one ends: the video's duration
    end: f64,
}

impl Segments {
    /// Returns where the video is cut, from the Keyframes of its Default Video Track.
    pub(super) fn of_keyframes(keyframes: &[Keyframe], duration: Duration) -> Self {
        let end = duration.as_secs_f64();
        // The video plays from its first Keyframe, which is its first frame in almost every file
        let first = keyframes
            .first()
            .map_or(0.0, |keyframe| keyframe.time.as_secs_f64());
        let mut starts = vec![first];
        let mut next_cut = TARGET_SEGMENT_SECONDS;

        for keyframe in keyframes {
            let time = keyframe.time.as_secs_f64();
            // A Keyframe past the end only comes from a duration the file understates
            if time >= next_cut && time > first && time < end {
                starts.push(time);
                next_cut = (time / TARGET_SEGMENT_SECONDS).floor() * TARGET_SEGMENT_SECONDS
                    + TARGET_SEGMENT_SECONDS;
            }
        }

        Self { starts, end }
    }

    /// Returns where a Text Track is cut: every 2 minutes over the stretch the video plays, which
    /// one ffmpeg run converts to WebVTT at a time.
    ///
    /// Subtitles run from the video's own start to its end, so that both playlists cover the same
    /// stretch, but need no Keyframe of their own: text can be cut anywhere. The last cut leaves
    /// no sliver of a segment behind, as it can be made anywhere.
    pub(super) fn of_subtitles(video: &Self) -> Self {
        let end = video.end;
        let first = video.start(0).unwrap_or_default();
        let mut starts = vec![first];

        let mut next = first + RUN_SECONDS;
        while end - next >= SHORTEST_SUBTITLE_SECONDS {
            starts.push(next);
            next += RUN_SECONDS;
        }

        Self { starts, end }
    }

    pub(super) fn count(&self) -> usize {
        self.starts.len()
    }

    /// Returns when the segment starts, or None when the video has no such segment.
    pub(super) fn start(&self, number: usize) -> Option<f64> {
        self.starts.get(number).copied()
    }

    /// Returns when the segment ends: when the next one starts, or when the video does.
    pub(super) fn end(&self, number: usize) -> f64 {
        self.starts.get(number + 1).copied().unwrap_or(self.end)
    }

    /// Returns when the lines of a Text Track's segment start: while the segment plays, or before
    /// the video's first frame for the first segment, as no other one can hold them.
    pub(super) fn line_starts(&self, number: usize) -> Range<f64> {
        let start = if number == 0 {
            0.0
        } else {
            self.start(number).unwrap_or_default()
        };
        start..self.end(number)
    }

    /// Returns how long the segment plays, in seconds.
    pub(super) fn duration(&self, number: usize) -> f64 {
        (self.end(number) - self.start(number).unwrap_or_default()).max(0.0)
    }

    /// Returns the longest segment, rounded up to seconds, which a media playlist states.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a segment lasts seconds, and never a negative number of them"
    )]
    pub(super) fn target_duration(&self) -> u64 {
        (0..self.count())
            .map(|number| self.duration(number).ceil() as u64)
            .max()
            .unwrap_or(1)
            .max(1)
    }

    /// Returns the last segment of the video a run that keeps this one makes: about 2 minutes of
    /// video later. A subtitle run makes its one segment, which is 2 minutes of its own.
    ///
    /// A run always makes the segment that was asked for, even one longer than a run on its own,
    /// which a video with a long gap between two Keyframes has.
    pub(super) fn last_in_run(&self, kept: usize) -> usize {
        let start = self.start(kept).unwrap_or_default();
        (kept..self.count())
            .take_while(|&number| self.end(number) - start <= RUN_SECONDS)
            .last()
            .unwrap_or(kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segments(keyframe_times: &[f64], duration_seconds: f64) -> Segments {
        let keyframes: Vec<Keyframe> = keyframe_times
            .iter()
            .map(|&seconds| Keyframe {
                time: Duration::from_secs_f64(seconds),
                bytes: 0,
            })
            .collect();
        Segments::of_keyframes(&keyframes, Duration::from_secs_f64(duration_seconds))
    }

    #[test]
    fn cuts_on_the_first_keyframe_after_every_six_seconds() {
        let keyframes = [0.0, 2.4, 5.3, 7.9, 11.3, 19.6, 27.9];

        let segments = segments(&keyframes, 30.0);

        assert_eq!(segments.count(), 4);
        assert_eq!(segments.start(0), Some(0.0));
        assert_eq!(segments.start(1), Some(7.9));
        assert_eq!(segments.start(2), Some(19.6));
        assert_eq!(segments.start(3), Some(27.9));
        assert_eq!(segments.end(3), 30.0);
    }

    #[test]
    fn starts_on_the_first_keyframe() {
        // A file whose first frame comes a frame after its start, such as a 24 fps video
        let segments = segments(&[0.042, 8.0], 20.0);

        assert_eq!(segments.start(0), Some(0.042));
        assert_eq!(segments.start(1), Some(8.0));
        assert!((segments.duration(0) - 7.958).abs() < 1e-9);
    }

    #[test]
    fn leaves_out_keyframes_past_the_end() {
        let segments = segments(&[0.0, 7.0, 40.0], 10.0);

        assert_eq!(segments.count(), 2);
        assert_eq!(segments.end(1), 10.0);
    }

    #[test]
    fn states_the_longest_segment() {
        let segments = segments(&[0.0, 7.0], 20.5);

        assert_eq!(segments.target_duration(), 14);
    }

    #[test]
    fn runs_make_about_two_minutes() {
        let keyframes: Vec<f64> = (0..100).map(|number| f64::from(number) * 6.0).collect();

        let segments = segments(&keyframes, 600.0);

        assert_eq!(segments.last_in_run(0), 19);
        assert_eq!(segments.last_in_run(50), 69);
        assert_eq!(segments.last_in_run(99), 99);
    }

    #[test]
    fn cuts_subtitles_every_two_minutes_over_the_video() {
        let segments = Segments::of_subtitles(&segments(&[0.5, 6.0], 300.0));

        // The video plays from its first Keyframe, and its subtitles with it
        assert_eq!(segments.count(), 3);
        assert_eq!(segments.start(0), Some(0.5));
        assert_eq!(segments.start(1), Some(120.5));
        assert_eq!(segments.end(2), 300.0);
        assert_eq!(segments.target_duration(), 120);
    }

    #[test]
    fn ends_the_subtitles_on_a_segment_worth_playing() {
        // A film a few hundredths of a second longer than two 2-minute segments
        let segments = Segments::of_subtitles(&segments(&[0.0], 240.02));

        // Its last cues play with the segment before, rather than in one of their own
        assert_eq!(segments.count(), 2);
        assert_eq!(segments.start(1), Some(120.0));
        assert!(
            (segments.duration(1) - 120.02).abs() < 1e-6,
            "{} is the last segment",
            segments.duration(1),
        );
    }

    #[test]
    fn cuts_subtitles_shorter_than_two_minutes_into_one_segment() {
        let segments = Segments::of_subtitles(&segments(&[0.0], 90.0));

        assert_eq!(segments.count(), 1);
        assert_eq!(segments.duration(0), 90.0);
    }

    #[test]
    fn puts_the_lines_before_the_first_frame_in_the_first_subtitle_segment() {
        let segments = Segments::of_subtitles(&segments(&[0.25], 300.0));

        assert_eq!(segments.line_starts(0), 0.0..120.25);
        assert_eq!(segments.line_starts(1), 120.25..240.25);
    }

    #[test]
    fn makes_a_segment_longer_than_a_run_on_its_own() {
        // A video whose first Keyframes are 3 minutes apart, which a long still gives
        let segments = segments(&[0.0, 180.0, 186.0], 200.0);

        assert_eq!(segments.last_in_run(0), 0);
        assert_eq!(segments.last_in_run(1), 2);
    }
}
