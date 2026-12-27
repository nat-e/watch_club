use std::{fs, path::PathBuf};

use image::{DynamicImage, ImageDecoder, ImageReader, LumaA, Rgb, RgbImage, Rgba, RgbaImage};
use sqlx::PgPool;
use tracing::instrument::WithSubscriber;
use watch_club::{
    AppContext,
    db::Pool,
    domain::accounts::{
        profile_pictures::{self, ProfilePictureFiles, ProfilePictureId, SetProfilePictureError},
        users::{self, CurrentUser, DeleteUserError},
    },
};
use watch_club_test_macros::database_test;

use crate::support::{self, images};

/// An app whose data folder a test looks into, and a User of it.
struct Instance {
    context: AppContext,
    user: CurrentUser,
    data_folder: PathBuf,
}

impl Instance {
    async fn new(db: &Pool) -> Self {
        let data_folder = support::temporary_folder();
        Self {
            context: AppContext {
                profile_picture_files: ProfilePictureFiles::in_data_folder(&data_folder),
                ..support::app_context(db).await
            },
            user: support::create_user(db, "ada").await,
            data_folder,
        }
    }

    async fn set(&self, image: Vec<u8>) -> Result<ProfilePictureId, SetProfilePictureError> {
        let user = profile_pictures::set(&self.context, self.user.id, image).await?;
        Ok(user.profile_picture_id.unwrap())
    }

    /// Saves the image as the User's Profile Picture, and returns the JPEG it became.
    async fn picture_of(&self, image: Vec<u8>) -> Vec<u8> {
        let picture_id = self.set(image).await.unwrap();
        self.read(picture_id).await.unwrap()
    }

    async fn read(&self, picture_id: ProfilePictureId) -> Option<Vec<u8>> {
        profile_pictures::read(&self.context.profile_picture_files, picture_id)
            .await
            .unwrap()
    }

    /// Returns the names of the files in the pictures' folder.
    fn files(&self) -> Vec<String> {
        fs::read_dir(self.data_folder.join("profile_pictures"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect()
    }
}

fn decode(jpeg: &[u8]) -> RgbImage {
    assert_eq!(image::guess_format(jpeg).unwrap(), image::ImageFormat::Jpeg);
    let picture = image::load_from_memory(jpeg).unwrap().into_rgb8();
    assert_eq!(picture.dimensions(), (256, 256));
    picture
}

fn color_profile_of(jpeg: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = ImageReader::new(std::io::Cursor::new(jpeg))
        .with_guessed_format()
        .unwrap()
        .into_decoder()
        .unwrap();
    decoder.icc_profile().unwrap()
}

/// Checks that the pixel has the color, give or take what the JPEG loses.
#[track_caller]
fn assert_color(picture: &RgbImage, (x, y): (u32, u32), expected: [u8; 3]) {
    let Rgb(color) = *picture.get_pixel(x, y);
    let is_close = color
        .iter()
        .zip(expected)
        .all(|(channel, expected)| channel.abs_diff(expected) <= 6);
    assert!(is_close, "{color:?} at ({x}, {y}), not {expected:?}");
}

const WHITE: [u8; 3] = [255, 255, 255];

#[database_test]
async fn saves_a_jpeg_a_png_and_a_webp_as_a_small_jpeg(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;
    let image = images::plain(images::GREEN);

    for upload in [
        images::jpeg(&image),
        images::png(&image),
        images::webp(&image),
    ] {
        let picture = decode(&instance.picture_of(upload).await);

        assert_color(&picture, (0, 0), images::GREEN);
        assert_color(&picture, (128, 128), images::GREEN);
    }
}

#[database_test]
async fn enlarges_a_small_image(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;
    let image = RgbImage::from_pixel(1, 1, Rgb(images::BLUE)).into();

    let picture = decode(&instance.picture_of(images::png(&image)).await);

    assert_color(&picture, (255, 255), images::BLUE);
}

#[database_test]
async fn turns_a_photo_upright_and_drops_its_metadata(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;

    let jpeg = instance
        .picture_of(images::jpeg_to_turn_right(&images::red_over_blue()))
        .await;

    // Its top went to the right
    let picture = decode(&jpeg);
    assert_color(&picture, (20, 128), images::BLUE);
    assert_color(&picture, (235, 128), images::RED);
    assert!(!jpeg.windows(4).any(|bytes| bytes == b"Exif"));
}

#[database_test]
async fn turns_a_webp_upright_and_keeps_its_color_profile(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;
    let color_profile = images::color_profile(*b"RGB ");

    let jpeg = instance
        .picture_of(images::webp_to_turn_right(
            &images::red_over_blue(),
            color_profile.clone(),
        ))
        .await;

    let picture = decode(&jpeg);
    assert_color(&picture, (20, 128), images::BLUE);
    assert_color(&picture, (235, 128), images::RED);
    assert_eq!(color_profile_of(&jpeg), Some(color_profile));
}

#[database_test]
async fn keeps_the_center_of_a_wide_image(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;

    let picture = decode(
        &instance
            .picture_of(images::png(&images::three_squares()))
            .await,
    );

    assert_color(&picture, (4, 128), images::GREEN);
    assert_color(&picture, (251, 128), images::GREEN);
}

#[database_test]
async fn puts_a_transparent_image_on_white_without_dark_edges(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;
    // Transparent pixels are often black under their transparency
    let half_white = RgbaImage::from_fn(1024, 1024, |x, _| {
        Rgba(if x < 511 { [0, 0, 0, 0] } else { [255; 4] })
    });

    let picture = decode(&instance.picture_of(images::png(&half_white.into())).await);

    for x in 0..256 {
        assert_color(&picture, (x, 128), WHITE);
    }
}

#[database_test]
async fn blends_half_transparent_pixels_with_white(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;
    let gray = image::ImageBuffer::from_pixel(300, 300, LumaA([0_u8, 128]));

    let picture = decode(
        &instance
            .picture_of(images::png(&DynamicImage::ImageLumaA8(gray)))
            .await,
    );

    assert_color(&picture, (128, 128), [127, 127, 127]);
}

#[database_test]
async fn saves_the_first_frame_of_an_animation(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;

    let picture = decode(&instance.picture_of(images::animated_webp()).await);

    assert_color(&picture, (128, 128), [254, 0, 0]);
}

#[database_test]
async fn keeps_only_the_color_profile_of_an_rgb_image(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;
    let rgb_image = images::plain(images::GREEN);
    let grayscale_image = DynamicImage::ImageLuma8(rgb_image.to_luma8());
    let rgb_profile = images::color_profile(*b"RGB ");

    let kept = instance
        .picture_of(images::jpeg_with_color_profile(
            &rgb_image,
            rgb_profile.clone(),
        ))
        .await;
    assert_eq!(color_profile_of(&kept), Some(rgb_profile.clone()));

    let mut huge_profile = rgb_profile.clone();
    huge_profile.resize(200_000, 0);
    for (image, profile) in [
        (&rgb_image, images::color_profile(*b"CMYK")),
        (&rgb_image, images::color_profile(*b"GRAY")),
        (&rgb_image, b"broken".to_vec()),
        (&rgb_image, huge_profile),
        (&grayscale_image, images::color_profile(*b"GRAY")),
        (&grayscale_image, rgb_profile),
    ] {
        let picture = instance
            .picture_of(images::jpeg_with_color_profile(image, profile))
            .await;
        decode(&picture);
        assert_eq!(color_profile_of(&picture), None);
    }
}

#[database_test]
async fn refuses_what_it_cannot_read_and_keeps_the_picture(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;
    let picture_id = instance
        .set(images::png(&images::plain(images::RED)))
        .await
        .unwrap();
    let jpeg = images::jpeg(&images::three_squares());
    let jpeg_with_thumbnail = images::jpeg_with_exif(&images::three_squares(), jpeg.clone());
    let png = images::png(&images::three_squares());
    let webp = images::webp(&images::three_squares());
    let small = images::plain(images::GREEN);
    let too_wide = RgbImage::new(4097, 1).into();
    let too_high = RgbImage::new(1, 4097).into();

    for (name, upload) in [
        ("nothing", Vec::new()),
        ("text", b"Not an image".to_vec()),
        ("a GIF", b"GIF89a\x01\0\x01\0\0\0\0;".to_vec()),
        ("the start of a JPEG", jpeg[..jpeg.len() / 2].to_vec()),
        (
            "the start of a JPEG with a thumbnail",
            jpeg_with_thumbnail[..jpeg_with_thumbnail.len() - 200].to_vec(),
        ),
        ("the header of a JPEG", jpeg[..100].to_vec()),
        ("the start of a PNG", png[..png.len() / 2].to_vec()),
        ("a wide PNG", images::png(&too_wide)),
        ("a high JPEG", images::jpeg(&too_high)),
        ("a wide WebP", images::webp(&too_wide)),
        ("the start of a WebP", webp[..webp.len() / 2].to_vec()),
        (
            "a WebP with an oversized color profile",
            images::webp_with_oversized_chunk(&small, *b"ICCP"),
        ),
        (
            "a WebP with oversized EXIF metadata",
            images::webp_with_oversized_chunk(&small, *b"EXIF"),
        ),
        (
            "an animated WebP with an oversized color profile",
            images::animated_webp_with_oversized_chunk(&small, *b"ICCP"),
        ),
        (
            "an animated WebP with oversized EXIF metadata",
            images::animated_webp_with_oversized_chunk(&small, *b"EXIF"),
        ),
        (
            "a WebP with frames nested in each other",
            images::webp_with_nested_frames(&small),
        ),
    ] {
        let result = instance.set(upload).await;

        assert!(
            matches!(result, Err(SetProfilePictureError::UnreadableImage)),
            "{name}: {result:?}"
        );
    }
    assert_eq!(instance.files(), [format!("{picture_id}.jpg")]);
    assert!(instance.read(picture_id).await.is_some());
}

#[database_test]
async fn takes_an_image_of_the_largest_size(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;
    let largest = image::ImageBuffer::from_pixel(4096, 4096, Rgba([65_535_u16, 0, 0, 65_535]));

    let picture = decode(
        &instance
            .picture_of(images::png(&DynamicImage::ImageRgba16(largest)))
            .await,
    );

    assert_color(&picture, (128, 128), [254, 0, 0]);
}

#[database_test]
async fn replaces_the_last_picture_and_its_file(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;
    let image = images::png(&images::plain(images::RED));

    let first_id = instance.set(image.clone()).await.unwrap();
    let second_id = instance.set(image).await.unwrap();

    assert_ne!(first_id, second_id);
    assert_eq!(instance.files(), [format!("{second_id}.jpg")]);
    assert!(instance.read(first_id).await.is_none());
}

#[database_test]
async fn leaves_one_file_after_two_uploads_at_once(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;
    let image = images::png(&images::plain(images::RED));
    instance.set(image.clone()).await.unwrap();

    let (first, second) = tokio::join!(instance.set(image.clone()), instance.set(image));
    first.unwrap();
    second.unwrap();

    assert_eq!(instance.files().len(), 1);
}

#[database_test]
async fn removes_the_picture_and_its_file(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;
    support::give_profile_picture(&instance.context, instance.user.id).await;

    // The second time, there's nothing to remove
    for _ in 0..2 {
        let user = profile_pictures::remove(&instance.context, instance.user.id)
            .await
            .unwrap();

        assert_eq!(user, instance.user);
        assert_eq!(instance.files(), [""; 0]);
    }
}

#[database_test]
async fn goes_on_without_a_warning_when_the_file_is_gone(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;
    let image = images::png(&images::plain(images::RED));
    instance.set(image.clone()).await.unwrap();

    let warnings = tempfile::NamedTempFile::new().unwrap();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .with_writer(warnings.reopen().map(std::sync::Mutex::new).unwrap())
        .finish();

    async {
        fs::remove_dir_all(&instance.data_folder).unwrap();
        let picture_id = instance.set(image).await.unwrap();
        assert_eq!(instance.files(), [format!("{picture_id}.jpg")]);

        fs::remove_dir_all(&instance.data_folder).unwrap();
        let user = profile_pictures::remove(&instance.context, instance.user.id)
            .await
            .unwrap();
        assert_eq!(user.profile_picture_id, None);
    }
    .with_subscriber(subscriber)
    .await;

    assert_eq!(fs::read_to_string(warnings.path()).unwrap(), "");
}

#[database_test]
async fn leaves_no_file_when_the_user_is_deleted_meanwhile(db: PgPool) {
    let instance = Instance::new(&watch_club::db::instrument(db)).await;
    users::delete(&instance.context, instance.user.id)
        .await
        .unwrap();

    let result = instance.set(images::png(&images::plain(images::RED))).await;

    assert!(matches!(result, Err(SetProfilePictureError::Internal(_))));
    assert_eq!(instance.files(), [""; 0]);
}

#[database_test]
async fn deleting_a_user_deletes_their_file(db: PgPool) {
    let db = watch_club::db::instrument(db);
    let instance = Instance::new(&db).await;
    let admin = support::create_instance_administrator(&db).await;
    support::give_profile_picture(&instance.context, instance.user.id).await;
    let admins_picture_id = support::give_profile_picture(&instance.context, admin.id).await;

    users::delete(&instance.context, instance.user.id)
        .await
        .unwrap();
    let refused = users::delete(&instance.context, admin.id).await;

    assert!(matches!(
        refused,
        Err(DeleteUserError::IsInstanceAdministrator)
    ));
    assert_eq!(instance.files(), [format!("{admins_picture_id}.jpg")]);
}

#[tokio::test]
async fn preparing_makes_an_empty_folder() {
    let data_folder = support::temporary_folder();

    ProfilePictureFiles::in_data_folder(&data_folder)
        .prepare()
        .await
        .unwrap();

    let pictures_folder = data_folder.join("profile_pictures");
    assert_eq!(fs::read_dir(pictures_folder).unwrap().count(), 0);
}

#[tokio::test]
async fn preparing_fails_when_the_folder_is_read_only() {
    let data_folder = support::temporary_folder();
    let pictures_folder = data_folder.join("profile_pictures");
    fs::create_dir_all(&pictures_folder).unwrap();
    let mut permissions = fs::metadata(&pictures_folder).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&pictures_folder, permissions).unwrap();

    let result = ProfilePictureFiles::in_data_folder(&data_folder)
        .prepare()
        .await;

    assert!(result.is_err());
}
