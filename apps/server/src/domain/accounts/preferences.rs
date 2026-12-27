//! User Preferences: a User's personal choices that shape their WatchClub experience.

use std::collections::BTreeSet;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgBindIterExt;
use sqlx_otel::QueryAnnotateExt;
use utoipa::ToSchema;

use super::users::{CurrentUser, UserId, UserRow};
use crate::{AppContext, domain::playback_sessions};

/// A User's personal choices that shape their WatchClub experience.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserPreferences {
    /// The User's language and country for WatchClub's interface
    pub locale: Locale,
    /// The User's default language for video playback
    pub audio_language: AudioLanguage,
    /// The User's default subtitle language for video playback, or none for no subtitles
    pub subtitle_language: Option<TrackLanguage>,
    /// The audio languages in which the User watches videos without subtitles
    pub languages_without_subtitles: BTreeSet<TrackLanguage>,
    /// Whether the User wants the SDH Text Track of each language that has one
    pub prefers_sdh: bool,
}

impl UserPreferences {
    /// Returns a new User's preferences: videos play in their original language, with subtitles in
    /// the language of the User's Locale, except when the audio is already in it.
    pub fn new(locale: Locale) -> Self {
        let language = match locale {
            Locale::EnUs => TrackLanguage::En,
            Locale::FrFr => TrackLanguage::Fr,
            Locale::PlPl => TrackLanguage::Pl,
        };
        Self {
            locale,
            audio_language: AudioLanguage::Original,
            subtitle_language: Some(language),
            languages_without_subtitles: BTreeSet::from([language]),
            prefers_sdh: false,
        }
    }
}

/// A language and country preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "locale")]
pub enum Locale {
    #[serde(rename = "en-US")]
    #[sqlx(rename = "en-US")]
    EnUs,
    #[serde(rename = "fr-FR")]
    #[sqlx(rename = "fr-FR")]
    FrFr,
    #[serde(rename = "pl-PL")]
    #[sqlx(rename = "pl-PL")]
    PlPl,
}

impl Locale {
    /// Every Locale
    pub const ALL: [Self; 3] = [Self::EnUs, Self::FrFr, Self::PlPl];

    /// Returns its BCP 47 language tag, such as `en-US`.
    pub const fn language_tag(self) -> &'static str {
        match self {
            Self::EnUs => "en-US",
            Self::FrFr => "fr-FR",
            Self::PlPl => "pl-PL",
        }
    }

    /// Returns its language's ISO 639-1 code, such as `en`.
    pub const fn language(self) -> &'static str {
        match self {
            Self::EnUs => "en",
            Self::FrFr => "fr",
            Self::PlPl => "pl",
        }
    }

    /// Returns its country's ISO 3166-1 code, such as `US`.
    pub const fn country(self) -> &'static str {
        match self {
            Self::EnUs => "US",
            Self::FrFr => "FR",
            Self::PlPl => "PL",
        }
    }
}

/// A language a User can choose for audio and subtitles, as its ISO 639-1 code.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, sqlx::Type, ToSchema,
)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum TrackLanguage {
    En,
    Fr,
    Pl,
}

impl TrackLanguage {
    /// Every language a User can choose
    pub const ALL: [Self; 3] = [Self::En, Self::Fr, Self::Pl];

    /// Returns its ISO 639-1 code, such as `en`.
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Fr => "fr",
            Self::Pl => "pl",
        }
    }
}

/// The language a User wants to hear: the Content's original language, or a Track Language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum AudioLanguage {
    Original,
    En,
    Fr,
    Pl,
}

impl AudioLanguage {
    /// Returns the language it asks for, or None for the Content's original language.
    pub const fn track_language(self) -> Option<TrackLanguage> {
        match self {
            Self::Original => None,
            Self::En => Some(TrackLanguage::En),
            Self::Fr => Some(TrackLanguage::Fr),
            Self::Pl => Some(TrackLanguage::Pl),
        }
    }
}

/// Saves the User's preferences, and returns the current User with the new preferences. The TV they
/// are on follows them.
#[tracing::instrument(skip_all, fields(user.id = %user_id))]
pub async fn save(
    context: &AppContext,
    user_id: UserId,
    preferences: &UserPreferences,
) -> anyhow::Result<CurrentUser> {
    let db = &context.db;
    let row = sqlx::query!(
        r#"
        UPDATE users
        SET locale = $2,
            audio_language = $3,
            subtitle_language = $4,
            languages_without_subtitles = $5,
            prefers_sdh = $6
        WHERE id = $1
        RETURNING id, username, profile_picture_id, locale, audio_language, subtitle_language,
            languages_without_subtitles, prefers_sdh, is_instance_administrator,
            old.locale AS previous_locale,
            old.audio_language AS previous_audio_language,
            old.subtitle_language AS previous_subtitle_language,
            old.languages_without_subtitles AS previous_languages_without_subtitles,
            old.prefers_sdh AS previous_prefers_sdh
        "#,
        user_id as UserId,
        preferences.locale as Locale,
        preferences.audio_language as AudioLanguage,
        preferences.subtitle_language as Option<TrackLanguage>,
        preferences.languages_without_subtitles.iter().bind_iter() as _,
        preferences.prefers_sdh,
    )
    .with_operation("UPDATE", "users")
    .fetch_one(db)
    .await
    .context("failed to save the User's preferences")?;

    let previous = UserPreferences {
        locale: row.previous_locale,
        audio_language: row.previous_audio_language,
        subtitle_language: row.previous_subtitle_language,
        languages_without_subtitles: row
            .previous_languages_without_subtitles
            .into_iter()
            .collect(),
        prefers_sdh: row.previous_prefers_sdh,
    };
    playback_sessions::announce_preferences_changed(context, user_id, &previous, preferences);

    Ok(CurrentUser::from(UserRow {
        id: row.id,
        username: row.username,
        profile_picture_id: row.profile_picture_id,
        locale: row.locale,
        audio_language: row.audio_language,
        subtitle_language: row.subtitle_language,
        languages_without_subtitles: row.languages_without_subtitles,
        prefers_sdh: row.prefers_sdh,
        is_instance_administrator: row.is_instance_administrator,
    }))
}
