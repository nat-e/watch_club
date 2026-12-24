//! Profile Pictures: the pictures that Users chose to show in their avatars, small JPEGs in the data
//! folder. `users` stores the ID of each User's.
//!
//! A crash or a client that disconnects while its picture is being saved can leave a file that no
//! User has, of about 15 KB. That's rare enough that nothing cleans them up.

use std::{
    fmt,
    io::{self, Cursor},
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::Context;
use image::{
    ColorType, DynamicImage, ImageDecoder, ImageEncoder, ImageError, ImageFormat, ImageReader,
    Limits, Rgb, RgbImage,
    codecs::jpeg::JpegEncoder,
    error::{DecodingError, ImageFormatHint, UnsupportedError},
    imageops::{self, FilterType},
    metadata::Orientation,
};
use serde::{Deserialize, Serialize};
use sqlx_otel::QueryAnnotateExt;
use tokio::{
    fs::{self, File},
    io::AsyncWriteExt,
};
use tracing::Level;
use utoipa::ToSchema;
use uuid::Uuid;

use super::users::{CurrentUser, UserId, UserRow};
use crate::AppContext;

/// The width and height of a Profile Picture's file, in pixels
const PICTURE_SIZE: u32 = 256;
/// The JPEG quality of a Profile Picture's file, out of 100
const JPEG_QUALITY: u8 = 85;
/// The largest width and height of an image that a User uploads, in pixels
const MAX_UPLOADED_SIDE: u32 = 4096;
/// The most memory decoding an image takes, in bytes: twice what the largest one takes, at 16 bits
/// per channel
const MAX_DECODING_MEMORY: u64 = 256 * 1024 * 1024;
/// The largest color profile a Profile Picture keeps, in bytes. Those of cameras and phones take a few
/// kilobytes, and a PNG can hide a huge one, as it compresses it
const MAX_COLOR_PROFILE_BYTES: usize = 64 * 1024;
/// The size of the header of a WebP's chunk, in bytes: its name, then its length
const RIFF_HEADER_BYTES: usize = 8;

/// The ID of a Profile Picture, which changes with each new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(transparent)]
pub struct ProfilePictureId(Uuid);

impl fmt::Display for ProfilePictureId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The files of Users' Profile Pictures, in the data folder.
#[derive(Clone, Debug)]
pub struct ProfilePictureFiles(Arc<Path>);

impl ProfilePictureFiles {
    /// Returns the files in this data folder. It touches no folder until a picture is saved or
    /// `prepare` is called.
    pub fn in_data_folder(data_folder: &Path) -> Self {
        Self(data_folder.join("profile_pictures").into())
    }

    /// Makes the pictures' folder, and checks that the server can write in it, so that a server that
    /// can't save pictures fails when it starts.
    pub async fn prepare(&self) -> anyhow::Result<()> {
        let check = self.0.join(".write_check");
        let checked: io::Result<()> = async {
            fs::create_dir_all(&self.0).await?;
            fs::write(&check, []).await?;
            fs::remove_file(&check).await
        }
        .await;
        checked.with_context(|| {
            format!(
                "failed to write in the Profile Pictures' folder {}",
                self.0.display()
            )
        })
    }

    fn path(&self, picture_id: ProfilePictureId) -> PathBuf {
        self.0.join(format!("{picture_id}.jpg"))
    }

    /// Writes the picture's file, and returns once it's on disk.
    async fn write(&self, picture_id: ProfilePictureId, jpeg: &[u8]) -> io::Result<()> {
        fs::create_dir_all(&self.0).await?;
        let mut file = File::create_new(self.path(picture_id)).await?;
        file.write_all(jpeg).await?;
        file.sync_all().await
    }
}

/// The reason a Profile Picture wasn't saved.
#[derive(Debug, thiserror::Error)]
pub enum SetProfilePictureError {
    /// Not a JPEG, PNG or WebP image, or one that is too large or broken
    #[error("the image can't be read")]
    UnreadableImage,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Makes the image the User's Profile Picture, in place of the last one, whose file it deletes. Keeps
/// the center square of an image that isn't one.
#[tracing::instrument(skip_all, fields(user.id = %user_id))]
pub async fn set(
    context: &AppContext,
    user_id: UserId,
    image: Vec<u8>,
) -> Result<CurrentUser, SetProfilePictureError> {
    let files = &context.profile_picture_files;
    let encoding = tracing::info_span!("encode_profile_picture");
    let encoded =
        tokio::task::spawn_blocking(move || encoding.in_scope(|| encode_profile_picture(&image)))
            .await
            .context("encoding a Profile Picture panicked")?;
    let jpeg = match encoded {
        Ok(jpeg) => jpeg,
        Err(error) => {
            tracing::event!(
                name: "accounts.profile_picture.unreadable",
                Level::WARN,
                exception.message = %error,
                "couldn't read the image a User uploaded",
            );
            return Err(SetProfilePictureError::UnreadableImage);
        }
    };

    // The file comes before the row, so that a saved ID always has its file
    let picture_id = ProfilePictureId(Uuid::new_v4());
    let saved = async {
        files
            .write(picture_id, &jpeg)
            .await
            .context("failed to write a Profile Picture's file")?;
        replace_picture_id(context, user_id, Some(picture_id)).await
    }
    .await;
    let (current_user, last_picture_id) = match saved {
        Ok(saved) => saved,
        Err(error) => {
            delete_file(files, picture_id).await;
            return Err(error.into());
        }
    };
    if let Some(last_picture_id) = last_picture_id {
        delete_file(files, last_picture_id).await;
    }

    tracing::event!(
        name: "accounts.profile_picture.saved",
        Level::INFO,
        profile_picture.id = %picture_id,
        "saved a User's Profile Picture",
    );
    Ok(current_user)
}

/// Removes the User's Profile Picture, if any.
#[tracing::instrument(skip_all, fields(user.id = %user_id))]
pub async fn remove(context: &AppContext, user_id: UserId) -> anyhow::Result<CurrentUser> {
    let (current_user, last_picture_id) = replace_picture_id(context, user_id, None).await?;
    if let Some(last_picture_id) = last_picture_id {
        delete_file(&context.profile_picture_files, last_picture_id).await;
        tracing::event!(
            name: "accounts.profile_picture.removed",
            Level::INFO,
            profile_picture.id = %last_picture_id,
            "removed a User's Profile Picture",
        );
    }
    Ok(current_user)
}

/// Returns a Profile Picture's JPEG, or None when there's no such file, such as when the data folder
/// was lost.
#[tracing::instrument(skip_all, fields(profile_picture.id = %picture_id))]
pub async fn read(
    files: &ProfilePictureFiles,
    picture_id: ProfilePictureId,
) -> anyhow::Result<Option<Vec<u8>>> {
    match fs::read(files.path(picture_id)).await {
        Ok(jpeg) => Ok(Some(jpeg)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).context("failed to read a Profile Picture's file"),
    }
}

/// Deletes a Profile Picture's file, if it's still there. Logs a failure rather than returning it, as
/// nobody sees the picture anymore.
pub(super) async fn delete_file(files: &ProfilePictureFiles, picture_id: ProfilePictureId) {
    match fs::remove_file(files.path(picture_id)).await {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => tracing::event!(
            name: "accounts.profile_picture.delete_failed",
            Level::WARN,
            profile_picture.id = %picture_id,
            exception.message = %error,
            "failed to delete a Profile Picture's file",
        ),
    }
}

/// Gives the User this Profile Picture, or none, and returns them with the ID of the one they had,
/// whose file is then the caller's to delete. Of two calls at once, each gets a different one.
async fn replace_picture_id(
    context: &AppContext,
    user_id: UserId,
    picture_id: Option<ProfilePictureId>,
) -> anyhow::Result<(CurrentUser, Option<ProfilePictureId>)> {
    let row = sqlx::query!(
        r#"
        UPDATE users
        SET profile_picture_id = $2
        WHERE id = $1
        RETURNING id, username, new.profile_picture_id, locale, audio_language, subtitle_language,
            languages_without_subtitles, is_instance_administrator,
            old.profile_picture_id AS "last_picture_id?: ProfilePictureId"
        "#,
        user_id as UserId,
        picture_id as Option<ProfilePictureId>,
    )
    .with_operation("UPDATE", "users")
    .fetch_one(&context.db)
    .await
    .context("failed to change the User's Profile Picture")?;

    let current_user = CurrentUser::from(UserRow {
        id: row.id,
        username: row.username,
        profile_picture_id: row.profile_picture_id,
        locale: row.locale,
        audio_language: row.audio_language,
        subtitle_language: row.subtitle_language,
        languages_without_subtitles: row.languages_without_subtitles,
        is_instance_administrator: row.is_instance_administrator,
    });
    Ok((current_user, row.last_picture_id))
}

/// Returns the JPEG of the Profile Picture that an uploaded image makes: its center square, upright
/// and on white, without its metadata, such as where a photo was taken.
fn encode_profile_picture(uploaded: &[u8]) -> Result<Vec<u8>, ImageError> {
    let (image, color_profile) = decode(uploaded)?;

    // Cropping copies the image
    let square = if image.width() == image.height() {
        image
    } else {
        let side = image.width().min(image.height());
        image.crop_imm(
            (image.width() - side) / 2,
            (image.height() - side) / 2,
            side,
            side,
        )
    };
    // Before resizing, which would blend the hidden color of transparent pixels into the edges
    let opaque = flatten_on_white(square);
    let picture = imageops::resize(&opaque, PICTURE_SIZE, PICTURE_SIZE, FilterType::Lanczos3);

    let mut jpeg = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY);
    if let Some(color_profile) = color_profile {
        // Without it, the picture still shows, with duller colors
        let _ = encoder.set_icc_profile(color_profile);
    }
    encoder.encode_image(&picture)?;
    Ok(jpeg)
}

/// Decodes a JPEG, PNG or WebP image, the first frame of an animated one, and turns it upright. Also
/// returns its color profile, when a JPEG in RGB can keep it.
fn decode(uploaded: &[u8]) -> Result<(DynamicImage, Option<Vec<u8>>), ImageError> {
    let mut reader = ImageReader::new(Cursor::new(uploaded)).with_guessed_format()?;
    match reader.format() {
        Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP) => {}
        other => {
            let format = other.map_or(ImageFormatHint::Unknown, ImageFormatHint::Exact);
            return Err(ImageError::Unsupported(UnsupportedError::from(format)));
        }
    }
    // The decoder paints what's missing of a truncated JPEG gray, rather than fail
    if reader.format() == Some(ImageFormat::Jpeg) && !has_jpeg_end(uploaded) {
        return Err(ImageError::Decoding(DecodingError::new(
            ImageFormat::Jpeg.into(),
            "the JPEG is truncated",
        )));
    }
    // The decoder allocates the size a chunk of metadata claims, up to 4 GiB, whatever the limits below
    if reader.format() == Some(ImageFormat::WebP) && !has_whole_webp_chunks(uploaded) {
        return Err(ImageError::Decoding(DecodingError::new(
            ImageFormat::WebP.into(),
            "a chunk of the WebP is longer than the file",
        )));
    }

    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_UPLOADED_SIDE);
    limits.max_image_height = Some(MAX_UPLOADED_SIDE);
    limits.max_alloc = Some(MAX_DECODING_MEMORY);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;

    // A picture with broken metadata still shows
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let color_profile = decoder.icc_profile().ok().flatten();
    let is_rgb = matches!(
        decoder.color_type(),
        ColorType::Rgb8 | ColorType::Rgba8 | ColorType::Rgb16 | ColorType::Rgba16
    );
    // Decoding turns CMYK into RGB, and a grayscale image becomes an RGB JPEG: their own profiles
    // would give it wrong colors
    let color_profile = color_profile.filter(|profile| {
        is_rgb && profile.get(16..20) == Some(b"RGB ") && profile.len() <= MAX_COLOR_PROFILE_BYTES
    });

    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok((image, color_profile))
}

/// Returns whether the JPEG has its end marker, past the segments of its metadata, whose thumbnail has
/// an end marker of its own.
fn has_jpeg_end(jpeg: &[u8]) -> bool {
    let mut rest = jpeg;
    while let Some(marker_start) = rest.iter().position(|&byte| byte == 0xFF) {
        rest = &rest[marker_start + 1..];
        match *rest {
            [0xD9, ..] => return true,
            // Not a segment: a padding byte, an escaped 0xFF of the pixels, or a marker without content
            [0xFF | 0x00 | 0x01 | 0xD0..=0xD8, ..] => {}
            // A segment, whose length counts its own two bytes
            [_, high, low, ..] => {
                let length = usize::from(u16::from_be_bytes([high, low]));
                rest = rest.get(1 + length..).unwrap_or_default();
            }
            _ => return false,
        }
    }
    false
}

/// Returns whether the WebP file holds all of its chunks, including those of an animation's frames.
fn has_whole_webp_chunks(webp: &[u8]) -> bool {
    // The file is one chunk itself, whose content starts with "WEBP"
    let Some((_, content)) = split_riff_chunk(webp) else {
        return false;
    };
    // Up to the end of the file rather than of its chunk, as the decoder reads a little past that one
    content.len() >= 4 && are_riff_chunks_whole(&webp[12..])
}

/// Returns whether each of these chunks, one after the other, ends within the bytes.
fn are_riff_chunks_whole(chunks: &[u8]) -> bool {
    let mut rest = chunks;
    // The decoder ignores a last header that is cut
    while rest.len() >= RIFF_HEADER_BYTES {
        let Some((name, content)) = split_riff_chunk(rest) else {
            return false;
        };
        // A frame of an animation: 16 bytes about it, then chunks of its own
        if name == b"ANMF" && !content.get(16..).is_some_and(are_riff_chunks_whole) {
            return false;
        }

        // A chunk with an odd length is followed by a padding byte
        let length = RIFF_HEADER_BYTES + content.len().next_multiple_of(2);
        rest = rest.get(length..).unwrap_or_default();
    }
    true
}

/// Returns the name and the content of the chunk that the bytes start with, or None when it's longer
/// than them.
fn split_riff_chunk(bytes: &[u8]) -> Option<(&[u8; 4], &[u8])> {
    let (name, rest) = bytes.split_first_chunk::<4>()?;
    let (length, rest) = rest.split_first_chunk::<4>()?;
    let length = usize::try_from(u32::from_le_bytes(*length)).ok()?;
    Some((name, rest.get(..length)?))
}

/// Returns the image on a white background, which shows through its transparent parts.
fn flatten_on_white(image: DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.into_rgb8();
    }

    let image = image.into_rgba8();
    RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let [red, green, blue, alpha] = image.get_pixel(x, y).0;
        let on_white = |channel: u8| {
            let blended = u32::from(channel) * u32::from(alpha) + 255 * (255 - u32::from(alpha));
            u8::try_from(blended / 255).expect("a mix of two bytes is a byte")
        };
        Rgb([on_white(red), on_white(green), on_white(blue)])
    })
}
