//! The Intro and the Credits that the TV Show Episodes of a season share: the same audio, near the
//! beginning or at the end of their videos.
//!
//! Chromaprint turns the audio into a fingerprint, a list of points of 32 bits, one every 0.124
//! seconds. The same audio gives nearly the same points, wherever it is in each video, so the
//! stretches where two fingerprints match are what two Episodes share.
//!
//! Two Episodes also share music in their scenes, and two steady noises, such as rain, look alike. So
//! what counts is where a stretch is, how long it lasts and how well it matches, and only then the
//! longest one wins.

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    ffi::OsStr,
    ops::RangeInclusive,
    path::Path,
    sync::LazyLock,
    time::Duration,
};

use anyhow::Context;
use rusty_chromaprint::{Configuration, Fingerprinter};

use super::{
    Marker, MarkerKind,
    programs::{self, ReadError},
};
use crate::domain::{
    contents::MediaId, library::media_files::SavedVideo, playback::tracks::original_audio_track,
};

/// The time ffmpeg has to read the audio of one fingerprint
const READ_TIMEOUT: Duration = Duration::from_mins(10);

/// The bits of 32 that two points can differ by and still match
const MAX_DIFFERENT_BITS: u32 = 6;

/// How far a match can be from the next one of the same stretch, in points: 3.5 seconds
const MAX_POINTS_BETWEEN_MATCHES: usize = 28;

/// The next Episodes of its season that each one is compared with
const PEER_COUNT: usize = 20;

/// Chromaprint's algorithm, which `fpcalc` uses by default
static CHROMAPRINT: LazyLock<Configuration> = LazyLock::new(Configuration::preset_test2);

/// The fingerprints of an Episode's audio: the points of each window, none for one without sound.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Fingerprints {
    pub(super) beginning: Vec<u32>,
    pub(super) end: Vec<u32>,
}

/// A stretch of an Episode's audio that has a fingerprint, where one kind of Marker is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Window {
    Beginning,
    End,
}

/// A searched TV Show Episode, to compare with the others of its season.
#[derive(Debug)]
pub(super) struct Episode {
    /// Of its video
    pub(super) duration: Duration,
    /// Those its file holds a Part of
    pub(super) media_ids: Vec<MediaId>,
    /// The kinds of the Markers it already has from its chapters
    pub(super) chapter_kinds: Vec<MarkerKind>,
    pub(super) fingerprints: Option<Fingerprints>,
}

/// A stretch where two fingerprints match, in points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SharedRun {
    start_in_earlier: usize,
    start_in_later: usize,
    length: usize,
}

/// What two Episodes share in a window: the Marker it gives each.
struct SharedMarker {
    /// In points
    length: usize,
    in_earlier: Marker,
    in_later: Marker,
}

impl Fingerprints {
    /// Reads the video's audio with ffmpeg, the same for every viewer, and returns its fingerprints, or
    /// None without an Audio Track.
    pub(super) async fn read(video: &SavedVideo) -> Result<Option<Self>, ReadError> {
        let original_language = video.original_language.as_deref();
        let Some(audio_track) = original_audio_track(&video.audio_tracks, original_language) else {
            return Ok(None);
        };

        let (path, duration) = (&video.path, video.duration);
        let stream_index = audio_track.track.stream_index;
        Ok(Some(Self {
            beginning: read_fingerprint(path, stream_index, Window::Beginning, duration).await?,
            end: read_fingerprint(path, stream_index, Window::End, duration).await?,
        }))
    }

    fn points(&self, window: Window) -> &[u32] {
        match window {
            Window::Beginning => &self.beginning,
            Window::End => &self.end,
        }
    }
}

impl Window {
    /// Returns the length of the window in a video of this duration.
    fn length(self, duration: Duration) -> Duration {
        let longest = match self {
            Self::Beginning => Duration::from_mins(10),
            Self::End => Duration::from_mins(6),
        };
        longest.min(duration / 4)
    }

    /// Returns where the window starts in a video of this duration.
    fn offset(self, duration: Duration) -> Duration {
        match self {
            Self::Beginning => Duration::ZERO,
            Self::End => duration.saturating_sub(self.length(duration)),
        }
    }

    /// Returns the kind of the Markers found in the window.
    const fn marker_kind(self) -> MarkerKind {
        match self {
            Self::Beginning => MarkerKind::Intro,
            Self::End => MarkerKind::Credits,
        }
    }

    /// Returns how long the Markers found in the window can be. A longer stretch is something else,
    /// rather than a Marker to cut.
    const fn marker_lengths(self) -> RangeInclusive<Duration> {
        match self {
            Self::Beginning => Duration::from_secs(10)..=Duration::from_secs(120),
            Self::End => Duration::from_secs(15)..=Duration::from_mins(5),
        }
    }
}

/// Reads the window of the audio with ffmpeg, and returns its fingerprint.
async fn read_fingerprint(
    path: &Path,
    stream_index: i32,
    window: Window,
    duration: Duration,
) -> Result<Vec<u32>, ReadError> {
    let seconds = |time: Duration| format!("{:.6}", time.as_secs_f64());
    let (offset, length) = (
        seconds(window.offset(duration)),
        seconds(window.length(duration)),
    );
    let stream = format!("0:{stream_index}");
    // `first_pts` fills with silence when the audio starts after the video: every time would be early
    let rate = CHROMAPRINT.sample_rate().to_string();
    let resample = format!("aresample={rate}:async=1:first_pts=0");

    let mut arguments: Vec<&OsStr> = ["-nostdin", "-hide_banner", "-loglevel", "error"]
        .into_iter()
        // From the file's start, whatever time it says it starts at
        .chain(["-ss", &offset, "-t", &length, "-i"])
        .map(OsStr::new)
        .collect();
    arguments.push(path.as_os_str());
    arguments.extend(["-map", &stream, "-af", &resample].map(OsStr::new));
    arguments.extend(["-ac", "1", "-ar", &rate, "-f", "s16le", "pipe:1"].map(OsStr::new));
    let audio = programs::read_output("ffmpeg", &arguments, path, READ_TIMEOUT).await?;

    // About a second of computing, which would hold up the async runtime
    let fingerprint = tokio::task::spawn_blocking(move || {
        let (samples, _) = audio.as_chunks();
        let samples: Vec<i16> = samples.iter().copied().map(i16::from_le_bytes).collect();
        fingerprint_of(&samples)
    });
    Ok(fingerprint
        .await
        .context("Chromaprint panicked")?
        .context("Chromaprint refused the audio")?)
}

/// Returns the fingerprint of the samples, which are mono, at Chromaprint's rate: no point when
/// they're too few.
fn fingerprint_of(samples: &[i16]) -> anyhow::Result<Vec<u32>> {
    let mut fingerprinter = Fingerprinter::new(&CHROMAPRINT);
    fingerprinter.start(CHROMAPRINT.sample_rate(), 1)?;
    fingerprinter.consume(samples);
    fingerprinter.finish();
    Ok(fingerprinter.fingerprint().to_vec())
}

/// Returns the Markers that each Episode of the season shares with others, in the Episodes' order,
/// which is the season's: none for one without fingerprints. Returns None once `is_stopping`, which it
/// asks before each comparison and at both ends.
///
/// Each Episode gets the longest Intro and the longest Credits of all its comparisons, except of the
/// kinds it has from its chapters.
pub(super) fn find_shared_markers(
    episodes: &[Episode],
    is_stopping: impl Fn() -> bool,
) -> Option<Vec<Vec<Marker>>> {
    if is_stopping() {
        return None;
    }

    let mut markers = vec![Vec::new(); episodes.len()];
    for window in [Window::Beginning, Window::End] {
        // With their length in points: one in seconds can differ between two videos by a rounding
        let mut longest: Vec<Option<(usize, Marker)>> = vec![None; episodes.len()];
        let mut keep_longest = |index: usize, length: usize, marker: Marker| {
            if longest[index].is_none_or(|(longest_length, _)| length > longest_length) {
                longest[index] = Some((length, marker));
            }
        };

        for (earlier_index, earlier) in episodes.iter().enumerate() {
            let next_ones = episodes.iter().enumerate().skip(earlier_index + 1);
            let peers = next_ones
                .filter(|(_, later)| earlier.can_compare_with(later))
                .take(PEER_COUNT);
            for (later_index, later) in peers {
                if is_stopping() {
                    return None;
                }
                if let Some(shared) = shared_marker(window, earlier, later) {
                    let kind = window.marker_kind();
                    if !earlier.chapter_kinds.contains(&kind) {
                        keep_longest(earlier_index, shared.length, shared.in_earlier);
                    }
                    if !later.chapter_kinds.contains(&kind) {
                        keep_longest(later_index, shared.length, shared.in_later);
                    }
                }
            }
        }

        for (episode_markers, longest) in markers.iter_mut().zip(longest) {
            episode_markers.extend(longest.map(|(_, marker)| marker));
        }
    }

    if is_stopping() {
        return None;
    }
    Some(markers)
}

impl Episode {
    /// Returns whether both have fingerprints, of different Media: two versions of an Episode share
    /// everything.
    fn can_compare_with(&self, other: &Self) -> bool {
        self.fingerprints.is_some()
            && other.fingerprints.is_some()
            && !self.media_ids.iter().any(|id| other.media_ids.contains(id))
    }

    /// Returns the Marker of a stretch of the window's points, or None when it's in an implausible
    /// place.
    fn marker_at(&self, window: Window, start: usize, length: usize) -> Option<Marker> {
        let offset = window.offset(self.duration);
        Marker::in_plausible_place(
            window.marker_kind(),
            offset + time_of(start),
            offset + time_of(start + length),
            self.duration,
        )
    }
}

/// Returns the Marker that two Episodes share in the window: the longest stretch of the right length
/// that is in a plausible place in both.
fn shared_marker(window: Window, earlier: &Episode, later: &Episode) -> Option<SharedMarker> {
    let kind = window.marker_kind();
    if earlier.chapter_kinds.contains(&kind) && later.chapter_kinds.contains(&kind) {
        return None;
    }

    let earlier_points = earlier.fingerprints.as_ref()?.points(window);
    let later_points = later.fingerprints.as_ref()?.points(window);
    let runs = shared_runs(earlier_points, later_points);

    // Alike nearly everywhere: the same video under two names, which says nothing of its Markers
    let shorter_length = earlier_points.len().min(later_points.len());
    if runs.iter().any(|run| run.length * 10 >= shorter_length * 9) {
        return None;
    }

    runs.into_iter()
        .filter(|run| window.marker_lengths().contains(&time_of(run.length)))
        .filter_map(|run| {
            let shared = SharedMarker {
                length: run.length,
                in_earlier: earlier.marker_at(window, run.start_in_earlier, run.length)?,
                in_later: later.marker_at(window, run.start_in_later, run.length)?,
            };
            Some((run, shared))
        })
        .min_by_key(|(run, _)| {
            (
                Reverse(run.length),
                run.start_in_earlier,
                run.start_in_later,
            )
        })
        .map(|(_, shared)| shared)
}

/// Returns the stretches where the two fingerprints match, except silence, and those that only look
/// alike.
fn shared_runs(earlier: &[u32], later: &[u32]) -> Vec<SharedRun> {
    // The points that are the same in both say how far apart the same audio can be. Each alignment is
    // where both fingerprints start being compared, so one of the two starts at 0
    let later_positions: HashMap<u32, usize> = later
        .iter()
        .enumerate()
        .map(|(position, &point)| (point, position))
        .collect();
    let alignments: HashSet<(usize, usize)> = earlier
        .iter()
        .enumerate()
        .filter_map(|(position, point)| {
            let position_in_later = *later_positions.get(point)?;
            let before_both = position.min(position_in_later);
            Some((position - before_both, position_in_later - before_both))
        })
        .collect();

    alignments
        .into_iter()
        .flat_map(|(earlier_start, later_start)| {
            let earlier = &earlier[earlier_start..];
            matching_runs(earlier, &later[later_start..])
                .into_iter()
                .filter(|run| {
                    let points = &earlier[run.first..=run.last];
                    run.match_count * 2 >= points.len() && is_sound(points)
                })
                .map(move |run| SharedRun {
                    start_in_earlier: earlier_start + run.first,
                    start_in_later: later_start + run.first,
                    length: run.last - run.first + 1,
                })
        })
        .collect()
}

/// A run of matches between two fingerprints that face each other.
struct MatchingRun {
    /// The positions of its first and last matches
    first: usize,
    last: usize,
    match_count: usize,
}

/// Returns the runs of the facing points that match, with short gaps.
fn matching_runs(earlier: &[u32], later: &[u32]) -> Vec<MatchingRun> {
    let mut runs: Vec<MatchingRun> = Vec::new();
    for (position, (one, other)) in earlier.iter().zip(later).enumerate() {
        if (one ^ other).count_ones() > MAX_DIFFERENT_BITS {
            continue;
        }
        match runs.last_mut() {
            Some(run) if position - run.last <= MAX_POINTS_BETWEEN_MATCHES => {
                run.last = position;
                run.match_count += 1;
            }
            _ => runs.push(MatchingRun {
                first: position,
                last: position,
                match_count: 1,
            }),
        }
    }
    runs
}

/// Returns whether the points are of some sound: silence repeats the same few.
fn is_sound(points: &[u32]) -> bool {
    let distinct_points: HashSet<u32> = points.iter().copied().collect();
    distinct_points.len() * 2 >= points.len()
}

/// Returns how long this number of points lasts.
fn time_of(point_count: usize) -> Duration {
    // Far below the 2^52 that a float holds exactly: a window has under 5,000 points
    #[expect(clippy::cast_precision_loss)]
    let point_count = point_count as f64;
    let point_seconds = f64::from(CHROMAPRINT.item_duration_in_seconds());
    Duration::from_secs_f64(point_count * point_seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 24 minutes, whose windows are 6 minutes long
    const DURATION: Duration = Duration::from_mins(24);

    /// Returns the points of this many seconds of audio, which no other seed gives: a hash of the
    /// seed and of each position.
    fn sound(seed: u32, seconds: f64) -> Vec<u32> {
        (0..point_count(seconds))
            .map(|position| {
                let mut hash = u64::from(seed) << 32 | u64::from(position);
                hash = (hash ^ (hash >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                hash = (hash ^ (hash >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                u32::try_from((hash ^ (hash >> 31)) >> 32).unwrap()
            })
            .collect()
    }

    /// Returns the number of points of this many seconds, rounded down.
    fn point_count(seconds: f64) -> u32 {
        let mut count = 0;
        while time_of(count as usize + 1).as_secs_f64() <= seconds {
            count += 1;
        }
        count
    }

    /// Returns an Episode of 24 minutes that holds this Media, with these fingerprints.
    fn episode(number: u128, beginning: &[Vec<u32>], end: &[Vec<u32>]) -> Episode {
        Episode {
            duration: DURATION,
            media_ids: vec![media_id(number)],
            chapter_kinds: Vec::new(),
            fingerprints: Some(Fingerprints {
                beginning: beginning.concat(),
                end: end.concat(),
            }),
        }
    }

    fn media_id(number: u128) -> MediaId {
        crate::domain::playback::versions::tests::media_id(number)
    }

    /// Returns an Episode whose beginning has these seconds of its season's Intro, 100 s in, among 300
    /// s of its own audio.
    fn with_intro(number: u32, intro_seconds: f64) -> Episode {
        let scenes = [sound(number, 100.0), sound(1000 + number, 200.0)];
        let intro = sound(9000, 200.0)[..point_count(intro_seconds) as usize].to_vec();
        episode(
            u128::from(number),
            &[scenes[0].clone(), intro, scenes[1].clone()],
            &[],
        )
    }

    /// Returns the end of an Episode, of 6 minutes: its own audio, the shared one, then its own again
    /// for the seconds left.
    fn end_with(number: u32, shared: &[u32], seconds_after: f64) -> Vec<Vec<u32>> {
        let after = sound(2000 + number, seconds_after);
        let all = point_count(360.0) as usize;
        let before = sound(number, 360.0)[..all - shared.len() - after.len()].to_vec();
        vec![before, shared.to_vec(), after]
    }

    /// Returns the Markers of each Episode, each with its kind and its length in seconds.
    fn lengths(episodes: &[Episode]) -> Vec<Vec<(MarkerKind, u64)>> {
        let length = |marker: &Marker| {
            let length = marker.end.checked_sub(marker.start).unwrap();
            (marker.kind, length.as_secs_f64().round())
        };
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        find_shared_markers(episodes, || false)
            .unwrap()
            .iter()
            .map(|markers| {
                markers
                    .iter()
                    .map(length)
                    .map(|(kind, seconds)| (kind, seconds as u64))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn prefers_the_credits_to_a_longer_music_of_the_last_scenes() {
        let (music, credits) = (sound(9001, 90.0), sound(9002, 45.0));
        let end = |number: u32, credits: &[u32]| {
            let last_scene = sound(3000 + number, 180.0 - 45.0);
            let shared = [music.clone(), last_scene].concat();
            let own_credits = sound(4000 + number, 45.0);
            let credits = if credits.is_empty() {
                &own_credits
            } else {
                credits
            };
            end_with(number, &[&shared, credits].concat(), 0.0)
        };
        let season = |credits: &[u32]| [1, 2].map(|n| episode(n.into(), &[], &end(n, credits)));

        let with_credits = season(&credits);
        let markers = find_shared_markers(&with_credits, || false).unwrap();

        assert_eq!(lengths(&with_credits), vec![[(MarkerKind::Credits, 45)]; 2]);
        for markers in markers {
            let start = markers[0].start.as_secs_f64();
            assert!((start - (24.0 * 60.0 - 45.0)).abs() < 1.0, "{start}");
        }
        assert_eq!(lengths(&season(&[])), vec![[]; 2]);
    }

    #[test]
    fn takes_credits_that_end_up_to_a_minute_before_the_end_of_both() {
        let credits = sound(9002, 45.0);
        let season = |after_the_second: f64| {
            [
                episode(1, &[], &end_with(1, &credits, 59.8)),
                episode(2, &[], &end_with(2, &credits, after_the_second)),
            ]
        };

        assert_eq!(lengths(&season(59.8)), vec![[(MarkerKind::Credits, 45)]; 2]);
        assert_eq!(lengths(&season(61.0)), vec![[]; 2]);
    }

    #[test]
    fn gives_each_episode_its_longest_marker_of_each_kind() {
        let intro = with_intro(1, 40.0).fingerprints.unwrap().beginning;
        let credits = sound(9002, 45.0);
        let episodes = [
            episode(1, &[intro], &end_with(1, &credits, 0.0)),
            // Shares 15 seconds of the Intro, and all the Credits
            episode(
                2,
                &[with_intro(2, 15.0).fingerprints.unwrap().beginning],
                &end_with(2, &credits, 0.0),
            ),
            with_intro(3, 40.0),
        ];

        assert_eq!(
            lengths(&episodes),
            [
                vec![(MarkerKind::Intro, 40), (MarkerKind::Credits, 45)],
                vec![(MarkerKind::Intro, 15), (MarkerKind::Credits, 45)],
                vec![(MarkerKind::Intro, 40)],
            ],
        );
    }

    #[test]
    fn places_the_marker_where_each_video_has_it() {
        let intro = sound(9000, 30.0);
        let episodes = [
            episode(1, &[sound(1, 20.0), intro.clone(), sound(11, 200.0)], &[]),
            episode(2, &[sound(2, 90.0), intro, sound(12, 200.0)], &[]),
        ];

        let markers = find_shared_markers(&episodes, || false).unwrap();

        for (markers, start) in markers.iter().zip([20.0, 90.0]) {
            let marker = markers[0];
            assert!(
                (marker.start.as_secs_f64() - start).abs() < 0.3,
                "{marker:?}"
            );
            assert!(
                (marker.end.as_secs_f64() - start - 30.0).abs() < 0.5,
                "{marker:?}"
            );
        }
    }

    #[test]
    fn rejects_a_stretch_that_is_too_long_or_too_short_rather_than_cut_it() {
        for (seconds, is_intro) in [(9.0, false), (10.5, true), (119.5, true), (121.0, false)] {
            let episodes = [with_intro(1, seconds), with_intro(2, seconds)];
            let markers = find_shared_markers(&episodes, || false).unwrap();
            assert_eq!(!markers[0].is_empty(), is_intro, "{seconds}");
        }

        for (seconds, is_credits) in [(14.0, false), (15.5, true), (299.0, true), (302.0, false)] {
            let credits = sound(9002, seconds);
            let episodes = [1, 2].map(|n| episode(n.into(), &[], &end_with(n, &credits, 0.0)));
            let markers = find_shared_markers(&episodes, || false).unwrap();
            assert_eq!(!markers[0].is_empty(), is_credits, "{seconds}");
        }
    }

    #[test]
    fn finds_nothing_in_the_same_video_under_two_names() {
        let shared = sound(9000, 91.0);
        let mostly = [1, 2].map(|n| episode(n.into(), &[shared.clone(), sound(n, 9.0)], &[]));
        let partly = [1, 2].map(|n| episode(n.into(), &[shared.clone(), sound(n, 12.0)], &[]));

        assert_eq!(lengths(&mostly), vec![[]; 2]);
        assert_eq!(lengths(&partly), vec![[(MarkerKind::Intro, 91)]; 2]);
    }

    #[test]
    fn needs_half_of_the_points_to_match() {
        // Every third point is the same, and the others have nothing in common
        let shared = sound(9000, 60.0);
        let noise = |number: u32, kept_every: usize| {
            let own = sound(5000 + number, 60.0);
            let points = shared.iter().zip(own).enumerate();
            points
                .map(|(position, (&shared, own))| {
                    if position % kept_every == 0 {
                        shared
                    } else {
                        own
                    }
                })
                .collect::<Vec<_>>()
        };
        let season = |kept_every: usize| {
            [1, 2].map(|n| episode(n.into(), &[noise(n, kept_every), sound(n, 200.0)], &[]))
        };

        assert_eq!(lengths(&season(3)), vec![[]; 2]);
        assert_eq!(lengths(&season(2)), vec![[(MarkerKind::Intro, 60)]; 2]);
    }

    #[test]
    fn finds_nothing_in_silence_or_without_points() {
        let silence = vec![627_964_279; 400];
        let silent = [1, 2].map(|n| episode(n.into(), &[silence.clone(), sound(n, 200.0)], &[]));
        assert_eq!(lengths(&silent), vec![[]; 2]);

        assert_eq!(
            lengths(&[episode(1, &[], &[]), with_intro(2, 30.0)]),
            vec![[]; 2]
        );
        assert_eq!(lengths(&[]), Vec::<Vec<_>>::new());
        assert_eq!(lengths(&[with_intro(1, 30.0)]), [[]]);
    }

    #[test]
    fn never_compares_two_files_that_hold_the_same_episode() {
        let mut both = with_intro(1, 30.0);
        both.media_ids = vec![media_id(1), media_id(2)];
        let second = with_intro(2, 30.0);

        assert_eq!(lengths(&[both, second]), vec![[]; 2]);
    }

    #[test]
    fn compares_an_episode_with_the_next_20_that_it_can() {
        // Only the first and the last share an Intro
        let season = |count: u32| {
            let mut episodes = vec![with_intro(1, 30.0)];
            // Another version of the first, which doesn't count
            episodes.push(with_intro(1, 30.0));
            episodes.extend((2..count).map(|n| episode(n.into(), &[sound(n, 100.0)], &[])));
            episodes.push(with_intro(count, 30.0));
            episodes[1].fingerprints = Some(Fingerprints::default());
            episodes
        };

        assert_eq!(lengths(&season(21))[0], [(MarkerKind::Intro, 30)]);
        assert_eq!(lengths(&season(22))[0], []);
    }

    #[test]
    fn leaves_out_a_kind_that_both_have_from_their_chapters() {
        let season = |chaptered_count: usize| {
            let mut episodes = [with_intro(1, 30.0), with_intro(2, 30.0)];
            for episode in &mut episodes[..chaptered_count] {
                episode.chapter_kinds = vec![MarkerKind::Intro];
            }
            episodes
        };

        // With one, the other still needs it
        assert_eq!(lengths(&season(1)), [vec![], vec![(MarkerKind::Intro, 30)]]);
        assert_eq!(lengths(&season(2)), vec![[]; 2]);
    }

    #[test]
    fn returns_nothing_whenever_it_is_stopped() {
        let stopped_at = |episodes: &[Episode], stopping_ask: usize| {
            let ask_count = std::cell::Cell::new(0);
            let markers = find_shared_markers(episodes, || {
                ask_count.set(ask_count.get() + 1);
                ask_count.get() == stopping_ask
            });
            (markers, ask_count.get())
        };

        // At the start, before each of the 3 comparisons of both windows, then at the end
        let season = [1, 2, 3].map(|number| with_intro(number, 30.0));
        for ask in 1..=8 {
            assert_eq!(stopped_at(&season, ask), (None, ask));
        }
        assert!(stopped_at(&season, 9).0.is_some());

        // Without anything to compare
        for ask in 1..=2 {
            assert_eq!(stopped_at(&season[..1], ask), (None, ask));
        }
    }

    #[test]
    fn makes_no_point_of_too_few_samples() {
        assert_eq!(fingerprint_of(&[]).unwrap(), Vec::<u32>::new());
        assert_eq!(fingerprint_of(&[1000; 100]).unwrap(), Vec::<u32>::new());
    }
}
