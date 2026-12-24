//! The rules of what plays: the Versions that Play can start a Media with, the Media File that comes
//! before and after another one, and where one starts.
//!
//! A Player and a TV play one Media File at a time, and both ask these rules what comes next. They
//! read nothing by themselves: `store` reads the videos, and `library` what tells them apart.
//!
//! Each move goes to a later Part, or to a later TV Show Episode, so following them always ends,
//! whatever Parts the videos share.

use std::{cmp::Reverse, collections::HashMap, time::Duration};

use crate::domain::{
    contents::MediaId,
    library::media_files::{MediaFileId, VideoSummary},
    watch_progress::LastPlayed,
};

/// A video that holds Parts of Media.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Video {
    pub(super) id: MediaFileId,
    /// How long it plays
    pub(super) duration: Duration,
    /// Every Part it holds, in watching order: one at least
    pub(super) parts: Vec<HeldPart>,
}

/// A Part of a Media that a video holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HeldPart {
    pub(super) media_id: MediaId,
    pub(super) number: i32,
    pub(super) name: Option<String>,
    /// Whether its video holds every Part of its Media that the Library has
    pub(super) is_of_whole_media: bool,
}

impl Video {
    /// Returns the Media it holds, in watching order.
    pub(super) fn media_ids(&self) -> Vec<MediaId> {
        let mut media_ids: Vec<MediaId> = self.parts.iter().map(|part| part.media_id).collect();
        media_ids.dedup();
        media_ids
    }

    /// Returns whether it holds every Part of its Media, so that none plays from another video too.
    pub(super) fn holds_its_whole_media(&self) -> bool {
        self.parts.iter().all(|part| part.is_of_whole_media)
    }

    /// Returns the numbers of the Parts of the Media it holds, in order.
    fn part_numbers(&self, media_id: MediaId) -> impl DoubleEndedIterator<Item = i32> {
        self.parts
            .iter()
            .filter(move |part| part.media_id == media_id)
            .map(|part| part.number)
    }

    /// Returns the number of the first Part of the Media it holds, or None when it holds none.
    pub(super) fn first_part_number(&self, media_id: MediaId) -> Option<i32> {
        self.part_numbers(media_id).next()
    }

    /// Returns the Media and the number of the Part it starts with.
    fn first_part(&self) -> (MediaId, i32) {
        (self.parts[0].media_id, self.parts[0].number)
    }

    fn shares_a_part_with(&self, other: &Self) -> bool {
        self.parts.iter().any(|part| {
            other
                .part_numbers(part.media_id)
                .any(|number| number == part.number)
        })
    }
}

/// A TV Show Episode that Play would start, before or after the video playing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EpisodeToStart {
    pub(super) media_id: MediaId,
    /// The Part that the User resumes in, if any
    pub(super) resume_part_number: Option<i32>,
}

/// A video, with what tells it from the others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SummarizedVideo {
    pub(super) video: Video,
    pub(super) summary: VideoSummary,
}

/// The videos that hold Parts of some Media: the rules choose among them.
#[derive(Debug)]
pub(super) struct Videos(Vec<SummarizedVideo>);

impl Videos {
    /// Returns the videos to choose among, which have to be all those that hold a Part of the Media
    /// that the rules are asked about. It leaves out those without a summary, which nothing could
    /// compare: when both are read in one snapshot, there are none.
    pub(super) fn new(
        videos: Vec<Video>,
        mut summaries: HashMap<MediaFileId, VideoSummary>,
    ) -> Self {
        let summarized = videos.into_iter().filter_map(|video| {
            let summary = summaries.remove(&video.id)?;
            Some(SummarizedVideo { video, summary })
        });
        Self(summarized.collect())
    }

    pub(super) fn get(&self, media_file_id: MediaFileId) -> Option<&SummarizedVideo> {
        self.0.iter().find(|it| it.video.id == media_file_id)
    }

    /// Returns each video, without its summary.
    pub(super) fn iter(&self) -> impl Iterator<Item = &Video> {
        self.0.iter().map(|it| &it.video)
    }

    /// Returns the Versions of the Media: the videos that start with the Part that the User resumes
    /// in, else those that start with its first Part in the Library.
    fn versions(
        &self,
        media_id: MediaId,
        resume_part_number: Option<i32>,
    ) -> Vec<&SummarizedVideo> {
        let starting_with = |number: Option<i32>| -> Vec<&SummarizedVideo> {
            self.0
                .iter()
                .filter(|it| number.is_some() && it.video.first_part_number(media_id) == number)
                .collect()
        };

        let to_resume = starting_with(resume_part_number);
        if !to_resume.is_empty() {
            return to_resume;
        }
        let first_part_number = self
            .iter()
            .filter_map(|video| video.first_part_number(media_id))
            .min();
        starting_with(first_part_number)
    }

    /// Returns the Versions of the Media as the User picks among them: the one to suggest, then the
    /// best ones first. It suggests the last video they played of the Content, else the closest to
    /// it, else the best one.
    ///
    /// `last_played` is that last video, which can be of another Media, or None when they played
    /// none, or when it's gone.
    pub(super) fn versions_to_pick(
        &self,
        media_id: MediaId,
        resume_part_number: Option<i32>,
        last_played: Option<(MediaFileId, &VideoSummary)>,
    ) -> Vec<&SummarizedVideo> {
        let mut versions = self.versions(media_id, resume_part_number);
        versions.sort_by_key(|it| {
            (
                Reverse(it.summary.definition),
                Reverse(it.summary.is_hdr),
                Reverse(it.summary.bit_rate),
                it.video.id,
            )
        });

        let suggested_id = last_played.and_then(|(last_id, last_summary)| {
            let is_a_version = versions.iter().any(|it| it.video.id == last_id);
            if is_a_version {
                return Some(last_id);
            }
            closest_to(last_summary, versions.iter().copied()).map(|it| it.video.id)
        });
        let suggested = versions
            .iter()
            .position(|it| Some(it.video.id) == suggested_id);
        if let Some(index) = suggested {
            versions[..=index].rotate_right(1);
        }
        versions
    }

    /// Returns the video that plays once this one ended: one that holds the next Part of its last
    /// Media, else one that Play starts the next TV Show Episode with.
    pub(super) fn after(
        &self,
        playing: &SummarizedVideo,
        next_episode: Option<EpisodeToStart>,
    ) -> Option<&SummarizedVideo> {
        let parts = &playing.video.parts;
        let last_media_id = parts[parts.len() - 1].media_id;
        self.with_next_part(playing, last_media_id)
            .or_else(|| self.starting_episode(playing, next_episode?))
    }

    /// Returns the video that Previous goes back to: one that holds the Part before this one's first
    /// Media, else one that Play starts the previous TV Show Episode with.
    pub(super) fn before(
        &self,
        playing: &SummarizedVideo,
        previous_episode: Option<EpisodeToStart>,
    ) -> Option<&SummarizedVideo> {
        self.with_previous_part(playing, playing.video.parts[0].media_id)
            .or_else(|| self.starting_episode(playing, previous_episode?))
    }

    /// Returns the videos that the Media plays from when this one of them plays, in order: those
    /// that come before it, and those that follow it.
    pub(super) fn playing_media<'a>(
        &'a self,
        playing: &'a SummarizedVideo,
        media_id: MediaId,
    ) -> Vec<&'a Video> {
        let mut before = Vec::new();
        let mut first = playing;
        while let Some(previous) = self.with_previous_part(first, media_id) {
            before.push(&previous.video);
            first = previous;
        }

        let mut videos: Vec<&Video> = before.into_iter().rev().collect();
        videos.push(&playing.video);
        let mut last = playing;
        while let Some(next) = self.with_next_part(last, media_id) {
            videos.push(&next.video);
            last = next;
        }
        videos
    }

    /// Returns the video to play for the next Part of the Media, after all those this one holds.
    fn with_next_part(
        &self,
        playing: &SummarizedVideo,
        media_id: MediaId,
    ) -> Option<&SummarizedVideo> {
        let last_number = playing.video.part_numbers(media_id).next_back()?;
        let next_number = self
            .part_numbers(media_id)
            .filter(|&number| number > last_number)
            .min()?;
        following(playing, self.holding_part(media_id, next_number))
    }

    /// Returns the video to play for the Part of the Media just before all those this one holds.
    fn with_previous_part(
        &self,
        playing: &SummarizedVideo,
        media_id: MediaId,
    ) -> Option<&SummarizedVideo> {
        let first_number = playing.video.first_part_number(media_id)?;
        let previous_number = self
            .part_numbers(media_id)
            .filter(|&number| number < first_number)
            .max()?;
        following(playing, self.holding_part(media_id, previous_number))
    }

    /// Returns the video that starts the TV Show Episode when this one plays before or after it.
    fn starting_episode(
        &self,
        playing: &SummarizedVideo,
        episode: EpisodeToStart,
    ) -> Option<&SummarizedVideo> {
        following(
            playing,
            self.versions(episode.media_id, episode.resume_part_number),
        )
    }

    /// Returns the numbers of the Parts of the Media that the videos hold.
    fn part_numbers(&self, media_id: MediaId) -> impl Iterator<Item = i32> {
        self.iter()
            .flat_map(move |video| video.part_numbers(media_id))
    }

    fn holding_part(&self, media_id: MediaId, number: i32) -> Vec<&SummarizedVideo> {
        self.0
            .iter()
            .filter(|it| it.video.part_numbers(media_id).any(|held| held == number))
            .collect()
    }
}

/// Returns where the video starts: at the position where the User stopped in it, or in one that
/// starts with the same Part, such as another copy. Else, or when it's shorter than that, at its
/// beginning.
///
/// `last_played` is what they last played of the Media it holds, among those with a position, and
/// `videos` are those that hold a Part of these Media.
pub(super) fn start_of<'a>(
    video: &Video,
    videos: impl IntoIterator<Item = &'a Video>,
    last_played: Option<LastPlayed>,
) -> Duration {
    let Some(LastPlayed {
        media_id,
        media_file_id,
        resume_point,
    }) = last_played
    else {
        return Duration::ZERO;
    };

    let stopped_in = videos.into_iter().find(|it| Some(it.id) == media_file_id);
    let first_part = match stopped_in {
        Some(stopped_in) => stopped_in.first_part(),
        // Gone, such as once a better copy replaced it: all that's left is its Part of that Media
        None => (media_id, resume_point.part_number),
    };
    if first_part == video.first_part() && resume_point.position < video.duration {
        resume_point.position
    } else {
        Duration::ZERO
    }
}

/// Returns which of the videos plays next to this one: the closest to it, among those that repeat
/// none of its Parts when there are any.
fn following<'a>(
    playing: &SummarizedVideo,
    candidates: Vec<&'a SummarizedVideo>,
) -> Option<&'a SummarizedVideo> {
    let (repeating, others): (Vec<_>, Vec<_>) = candidates
        .into_iter()
        .partition(|candidate| candidate.video.shares_a_part_with(&playing.video));
    let candidates = if others.is_empty() { repeating } else { others };
    closest_to(&playing.summary, candidates)
}

/// Returns the closest of the videos to the one of this summary: the closest Definition, the higher
/// of two as close, then HDR or not alike, then the same Source, then the closest bit rate, then the
/// oldest.
fn closest_to<'a>(
    reference: &VideoSummary,
    candidates: impl IntoIterator<Item = &'a SummarizedVideo>,
) -> Option<&'a SummarizedVideo> {
    candidates.into_iter().min_by_key(|candidate| {
        let summary = &candidate.summary;
        let steps = (summary.definition as u8).abs_diff(reference.definition as u8);
        (
            steps,
            Reverse(summary.definition),
            summary.is_hdr != reference.is_hdr,
            summary.source_id != reference.source_id,
            summary.bit_rate.abs_diff(reference.bit_rate),
            candidate.video.id,
        )
    })
}

#[cfg(test)]
pub(super) mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::domain::{
        library::tracks::Definition::{self, Hd720, Hd1080, Sd, Uhd4k},
        sources::SourceId,
        watch_progress::ResumePoint,
    };

    pub(in crate::domain::playback) fn file_id(number: u128) -> MediaFileId {
        MediaFileId::from_bytes(*Uuid::from_u128(number).as_bytes())
    }

    pub(in crate::domain::playback) fn media_id(number: u128) -> MediaId {
        MediaId::from_bytes(*Uuid::from_u128(number).as_bytes())
    }

    /// Returns a video of an hour that holds these Parts, each the Media's number then its own. The
    /// lower its number, the older it is.
    pub(in crate::domain::playback) fn video(number: u128, parts: &[(u128, i32)]) -> Video {
        Video {
            id: file_id(number),
            duration: Duration::from_hours(1),
            parts: parts
                .iter()
                .map(|&(media, number)| HeldPart {
                    media_id: media_id(media),
                    number,
                    name: None,
                    is_of_whole_media: false,
                })
                .collect(),
        }
    }

    /// Returns the summary of a video in SDR, of the first Source.
    fn summary(definition: Definition, megabits_per_second: i64) -> VideoSummary {
        VideoSummary {
            source_id: source(1),
            file_name: "Example.mkv".to_owned(),
            size: 1_000_000_000,
            bit_rate: megabits_per_second * 1_000_000,
            definition,
            is_hdr: false,
            audio_languages: Vec::new(),
        }
    }

    fn source(number: u128) -> SourceId {
        serde_json::from_value(Uuid::from_u128(number).to_string().into()).unwrap()
    }

    /// Returns these videos, all alike.
    fn alike(videos: Vec<Video>) -> Videos {
        let summaries = videos
            .iter()
            .map(|video| (video.id, summary(Hd1080, 10)))
            .collect();
        Videos::new(videos, summaries)
    }

    /// Returns copies of the first Part of Media 1, numbered from 1.
    fn copies(summaries: &[VideoSummary]) -> Videos {
        let numbered = || (1..).zip(summaries);
        Videos::new(
            numbered()
                .map(|(number, _)| video(number, &[(1, 1)]))
                .collect(),
            numbered()
                .map(|(number, summary)| (file_id(number), summary.clone()))
                .collect(),
        )
    }

    /// Returns the number of the video that `video` gave.
    fn number(it: &SummarizedVideo) -> u128 {
        Uuid::from_bytes(*it.video.id.as_bytes()).as_u128()
    }

    fn after(videos: &Videos, playing: u128, next: Option<EpisodeToStart>) -> Option<u128> {
        let playing = videos.get(file_id(playing)).unwrap();
        videos.after(playing, next).map(number)
    }

    fn before(videos: &Videos, playing: u128, previous: Option<EpisodeToStart>) -> Option<u128> {
        let playing = videos.get(file_id(playing)).unwrap();
        videos.before(playing, previous).map(number)
    }

    fn to_pick(
        videos: &Videos,
        resume_part: Option<i32>,
        last: Option<(u128, &VideoSummary)>,
    ) -> Vec<u128> {
        let last = last.map(|(number, summary)| (file_id(number), summary));
        videos
            .versions_to_pick(media_id(1), resume_part, last)
            .into_iter()
            .map(number)
            .collect()
    }

    /// Returns the Episode as Play starts it for a User who never did.
    fn episode(media: u128) -> EpisodeToStart {
        EpisodeToStart {
            media_id: media_id(media),
            resume_part_number: None,
        }
    }

    #[test]
    fn offers_the_videos_that_start_with_the_part_to_resume_in() {
        // Whole, in two Parts, and one video of Parts 2 and 3
        let videos = alike(vec![
            video(1, &[(1, 1), (1, 2)]),
            video(2, &[(1, 1)]),
            video(3, &[(1, 2)]),
            video(4, &[(1, 2), (1, 3)]),
        ]);

        assert_eq!(to_pick(&videos, None, None), [1, 2]);
        assert_eq!(to_pick(&videos, Some(2), None), [3, 4]);
        // No video starts with it anymore
        assert_eq!(to_pick(&videos, Some(3), None), [1, 2]);
    }

    #[test]
    fn offers_the_first_part_in_the_library_even_when_its_not_the_first() {
        let videos = alike(vec![video(1, &[(1, 3)]), video(2, &[(1, 2)])]);

        assert_eq!(to_pick(&videos, None, None), [2]);
        assert_eq!(to_pick(&alike(Vec::new()), None, None), []);
    }

    #[test]
    fn offers_the_best_ones_first_after_the_one_to_suggest() {
        let hdr = VideoSummary {
            is_hdr: true,
            ..summary(Uhd4k, 40)
        };
        let videos = copies(&[
            summary(Sd, 2),
            summary(Uhd4k, 60),
            summary(Hd1080, 10),
            hdr,
            summary(Hd1080, 20),
            summary(Hd1080, 20),
        ]);

        assert_eq!(to_pick(&videos, None, None), [4, 2, 5, 6, 3, 1]);
        // Itself, though another one is as close and older
        let last = summary(Hd1080, 20);
        assert_eq!(to_pick(&videos, None, Some((6, &last))), [6, 4, 2, 5, 3, 1]);
    }

    #[test]
    fn suggests_the_closest_to_the_last_video_of_another_episode() {
        let videos = copies(&[summary(Uhd4k, 40), summary(Hd720, 5)]);
        let last = summary(Sd, 2);

        assert_eq!(to_pick(&videos, None, Some((9, &last))), [2, 1]);
    }

    #[test]
    fn leaves_out_a_video_that_nothing_can_compare() {
        let videos = vec![video(1, &[(1, 1)]), video(2, &[(1, 1)])];
        let summaries = HashMap::from([(file_id(2), summary(Sd, 2))]);
        let videos = Videos::new(videos, summaries);
        let last = summary(Uhd4k, 40);

        assert_eq!(to_pick(&videos, None, Some((9, &last))), [2]);
    }

    #[test]
    fn follows_the_definition_then_hdr_then_the_source_then_the_bit_rate() {
        let hdr = |summary| VideoSummary {
            is_hdr: true,
            ..summary
        };
        let elsewhere = |summary| VideoSummary {
            source_id: source(2),
            ..summary
        };
        let playing = summary(Hd1080, 10);
        for (closer, farther) in [
            // The higher of two as close
            (summary(Uhd4k, 40), summary(Hd720, 10)),
            (hdr(elsewhere(summary(Hd1080, 90))), summary(Uhd4k, 10)),
            (elsewhere(summary(Hd1080, 90)), hdr(summary(Hd1080, 10))),
            (summary(Hd1080, 90), elsewhere(summary(Hd1080, 10))),
            (summary(Hd1080, 8), summary(Hd1080, 13)),
        ] {
            let videos = vec![
                video(1, &[(1, 1)]),
                video(2, &[(2, 1)]),
                video(3, &[(2, 1)]),
            ];
            let summaries = [playing.clone(), farther, closer];
            let videos = Videos::new(videos, (1..).map(file_id).zip(summaries).collect());

            assert_eq!(after(&videos, 1, Some(episode(2))), Some(3), "{videos:?}");
        }

        // The oldest of two alike
        let videos = alike(vec![
            video(1, &[(1, 1)]),
            video(2, &[(2, 1)]),
            video(3, &[(2, 1)]),
        ]);
        assert_eq!(after(&videos, 1, Some(episode(2))), Some(2));
    }

    #[test]
    fn moves_to_the_next_part_without_repeating_any() {
        // The whole Media is older than its two Parts
        let videos = alike(vec![
            video(1, &[(1, 1), (1, 2)]),
            video(2, &[(1, 1)]),
            video(3, &[(1, 2)]),
            video(4, &[(2, 1)]),
        ]);

        assert_eq!(after(&videos, 2, Some(episode(2))), Some(3));
        assert_eq!(after(&videos, 1, Some(episode(2))), Some(4));
        assert_eq!(after(&videos, 3, Some(episode(2))), Some(4));
        assert_eq!(before(&videos, 3, None), Some(2));
        assert_eq!(before(&videos, 2, None), None);
        assert_eq!(after(&videos, 3, None), None);
    }

    #[test]
    fn repeats_a_part_when_nothing_else_holds_the_next_one() {
        let videos = alike(vec![video(1, &[(1, 1)]), video(2, &[(1, 1), (1, 2)])]);

        assert_eq!(after(&videos, 1, None), Some(2));
        assert_eq!(after(&videos, 2, None), None);
    }

    #[test]
    fn starts_the_next_episode_where_its_user_resumes() {
        let videos = alike(vec![
            video(1, &[(1, 1)]),
            video(2, &[(2, 1)]),
            video(3, &[(2, 2)]),
        ]);
        let resumed = EpisodeToStart {
            media_id: media_id(2),
            resume_part_number: Some(2),
        };

        assert_eq!(after(&videos, 1, Some(resumed)), Some(3));
        assert_eq!(after(&videos, 1, Some(episode(2))), Some(2));
    }

    #[test]
    fn goes_around_a_video_of_two_episodes() {
        let videos = alike(vec![
            video(1, &[(1, 1)]),
            video(2, &[(2, 1), (3, 1)]),
            video(3, &[(4, 1)]),
        ]);

        assert_eq!(after(&videos, 1, Some(episode(2))), Some(2));
        assert_eq!(after(&videos, 2, Some(episode(4))), Some(3));
        assert_eq!(before(&videos, 3, Some(episode(3))), Some(2));
        assert_eq!(before(&videos, 2, Some(episode(1))), Some(1));
    }

    #[test]
    fn always_reaches_an_end_whatever_the_videos_share() {
        let videos = alike(vec![
            video(1, &[(1, 1), (1, 2), (1, 3)]),
            video(2, &[(1, 1), (1, 2)]),
            video(3, &[(1, 2), (1, 3), (2, 1)]),
            video(4, &[(1, 2)]),
            video(5, &[(2, 1), (3, 1)]),
            video(6, &[(2, 2), (3, 1)]),
            video(7, &[(3, 1)]),
            video(8, &[(3, 2)]),
        ]);
        // The Episodes around a video, among the three
        let around = |playing: &SummarizedVideo| {
            let holds = |media| playing.video.media_ids().contains(&media_id(media));
            let previous = (1..=2)
                .rev()
                .find(|&media| !holds(media) && holds(media + 1));
            let next = (2..=3).find(|&media| !holds(media) && holds(media - 1));
            (previous.map(episode), next.map(episode))
        };

        for start in &videos.0 {
            let mut last = start;
            let mut move_count = 0;
            while let Some(next) = videos.after(last, around(last).1) {
                last = next;
                move_count += 1;
                assert!(move_count < videos.0.len(), "from {start:?}");
            }
            assert_eq!(last.video.parts.last().unwrap().number, 2, "from {start:?}");

            let mut first = start;
            let mut move_count = 0;
            while let Some(previous) = videos.before(first, around(first).0) {
                first = previous;
                move_count += 1;
                assert!(move_count < videos.0.len(), "from {start:?}");
            }
            assert_eq!(first.video.first_part(), (media_id(1), 1), "from {start:?}");
        }
    }

    /// Returns where the video starts once its User stopped 30 minutes into another one, which is
    /// None once it's gone, at this Part.
    fn start_after_stopping_in(
        videos: &[Video],
        started: u128,
        stopped_in: Option<u128>,
        (media, part_number): (u128, i32),
    ) -> Duration {
        let last_played = LastPlayed {
            media_id: media_id(media),
            media_file_id: stopped_in.map(file_id),
            resume_point: ResumePoint {
                part_number,
                position: Duration::from_mins(30),
            },
        };
        let started = videos.iter().find(|it| it.id == file_id(started)).unwrap();
        start_of(started, videos, Some(last_played))
    }

    #[test]
    fn starts_where_the_user_stopped_in_a_video_that_starts_with_the_same_part() {
        let mut short_copy = video(5, &[(1, 1)]);
        short_copy.duration = Duration::from_mins(20);
        let videos = [
            video(1, &[(1, 1)]),
            video(2, &[(1, 1), (1, 2)]),
            video(3, &[(1, 2)]),
            video(4, &[(1, 2), (2, 1)]),
            short_copy,
            video(6, &[(2, 1)]),
        ];
        let half = Duration::from_mins(30);

        assert_eq!(start_after_stopping_in(&videos, 1, Some(1), (1, 1)), half);
        assert_eq!(start_after_stopping_in(&videos, 2, Some(1), (1, 1)), half);
        // Its video is gone
        assert_eq!(start_after_stopping_in(&videos, 3, Some(9), (1, 2)), half);
        assert_eq!(start_after_stopping_in(&videos, 4, None, (1, 2)), half);
        // Another Part
        for (started, stopped_in, part) in [
            (3, Some(1), (1, 1)),
            (1, Some(3), (1, 2)),
            (1, None, (1, 2)),
            // Which comes later in the video they stopped in
            (6, Some(4), (2, 1)),
            // Shorter than that
            (5, Some(1), (1, 1)),
        ] {
            assert_eq!(
                start_after_stopping_in(&videos, started, stopped_in, part),
                Duration::ZERO,
                "{started} after {stopped_in:?}"
            );
        }
        assert_eq!(start_of(&videos[0], &videos, None), Duration::ZERO);
    }
}
