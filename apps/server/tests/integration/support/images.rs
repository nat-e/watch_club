//! Images that Users upload as their Profile Pictures, drawn by the tests.

use std::{io::Cursor, process::Command};

use image::{
    ColorType, DynamicImage, ImageEncoder, ImageFormat, Rgb, RgbImage,
    codecs::{jpeg::JpegEncoder, webp::WebPEncoder},
};

use super::temporary_folder;

pub const RED: [u8; 3] = [220, 30, 30];
pub const GREEN: [u8; 3] = [30, 180, 30];
pub const BLUE: [u8; 3] = [30, 30, 220];

/// Returns a square of this color, larger than a Profile Picture.
pub fn plain(color: [u8; 3]) -> DynamicImage {
    RgbImage::from_pixel(400, 400, Rgb(color)).into()
}

/// Returns an image three times as wide as it's high: a red square, a green one, then a blue one.
pub fn three_squares() -> DynamicImage {
    RgbImage::from_fn(900, 300, |x, _| {
        Rgb(match x {
            0..300 => RED,
            300..600 => GREEN,
            _ => BLUE,
        })
    })
    .into()
}

/// Returns a square whose top half is red, and bottom half blue.
pub fn red_over_blue() -> DynamicImage {
    RgbImage::from_fn(400, 400, |_, y| Rgb(if y < 200 { RED } else { BLUE })).into()
}

pub fn png(image: &DynamicImage) -> Vec<u8> {
    encode(image, ImageFormat::Png)
}

pub fn jpeg(image: &DynamicImage) -> Vec<u8> {
    encode(image, ImageFormat::Jpeg)
}

pub fn webp(image: &DynamicImage) -> Vec<u8> {
    encode(image, ImageFormat::WebP)
}

fn encode(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut file = Cursor::new(Vec::new());
    image.write_to(&mut file, format).unwrap();
    file.into_inner()
}

/// Returns a JPEG that asks viewers to turn it a quarter to the right, as a phone held upright does.
pub fn jpeg_to_turn_right(image: &DynamicImage) -> Vec<u8> {
    jpeg_with_exif(image, exif_to_turn_right())
}

/// Returns a WebP that asks viewers to turn it a quarter to the right, with this color profile.
pub fn webp_to_turn_right(image: &DynamicImage, color_profile: Vec<u8>) -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = WebPEncoder::new_lossless(&mut file);
    encoder.set_exif_metadata(exif_to_turn_right()).unwrap();
    encoder.set_icc_profile(color_profile).unwrap();
    image.write_with_encoder(encoder).unwrap();
    file
}

fn exif_to_turn_right() -> Vec<u8> {
    // A TIFF header, then one entry: the orientation, 6
    let mut exif = b"II*\0\x08\0\0\0\x01\0".to_vec();
    exif.extend(b"\x12\x01\x03\0\x01\0\0\0\x06\0\0\0");
    exif.extend(b"\0\0\0\0");
    exif
}

/// Returns a JPEG with this EXIF metadata, which can hold a thumbnail.
pub fn jpeg_with_exif(image: &DynamicImage, exif: Vec<u8>) -> Vec<u8> {
    jpeg_with(image, |encoder| encoder.set_exif_metadata(exif).unwrap())
}

/// Returns a JPEG with this color profile.
pub fn jpeg_with_color_profile(image: &DynamicImage, color_profile: Vec<u8>) -> Vec<u8> {
    jpeg_with(image, |encoder| {
        encoder.set_icc_profile(color_profile).unwrap();
    })
}

fn jpeg_with(
    image: &DynamicImage,
    add_metadata: impl FnOnce(&mut JpegEncoder<&mut Vec<u8>>),
) -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = JpegEncoder::new(&mut file);
    add_metadata(&mut encoder);
    let color_type: ColorType = image.color();
    encoder
        .write_image(
            image.as_bytes(),
            image.width(),
            image.height(),
            color_type.into(),
        )
        .unwrap();
    file
}

/// Returns a WebP whose last chunk, of metadata such as `EXIF`, claims to be 4 GiB long.
pub fn webp_with_oversized_chunk(image: &DynamicImage, name: [u8; 4]) -> Vec<u8> {
    let flags = match &name {
        b"ICCP" => 0b0010_0000,
        b"EXIF" => 0b0000_1000,
        b"XMP " => 0b0000_0100,
        _ => 0,
    };
    let mut chunks = extended_webp_header(image, flags);
    chunks.extend(webp_pixels(image));
    chunks.extend(oversized_riff_chunk(name));
    webp_file(&chunks)
}

/// Returns an animated WebP whose chunks all end within the file, but whose frame's pixels start like
/// a chunk that claims to be 4 GiB long. The decoder takes them for the frame's second chunk, as it
/// doesn't skip the content of the first.
pub fn animated_webp_with_oversized_chunk(image: &DynamicImage, name: [u8; 4]) -> Vec<u8> {
    let pixels = riff_chunk(*b"VP8L", &oversized_riff_chunk(name));
    let second_chunk = riff_chunk(*b"VP8 ", &[]);
    webp_with_frame(image, &[pixels, second_chunk].concat())
}

/// Returns an animated WebP of about 2 MB, whose frame holds a frame, which holds another, and so on.
pub fn webp_with_nested_frames(image: &DynamicImage) -> Vec<u8> {
    const NESTED_FRAMES: u32 = 80_000;
    // The header of a frame's chunk, then what describes the frame
    const FRAME_BYTES: u32 = 8 + 16;

    let frames: Vec<u8> = (0..NESTED_FRAMES)
        .rev()
        .flat_map(|inner_frames| {
            let length = 16 + inner_frames * FRAME_BYTES;
            [b"ANMF".as_slice(), &length.to_le_bytes(), &[0; 16]].concat()
        })
        .collect();
    webp_with_frame(image, &frames)
}

/// Returns an animated WebP whose only frame, as large as the image, holds these chunks.
fn webp_with_frame(image: &DynamicImage, frame_chunks: &[u8]) -> Vec<u8> {
    // Its place, its size, its duration and its flags
    let mut frame = vec![0; 6];
    frame.extend(webp_size(image));
    frame.extend([0; 4]);
    frame.extend(frame_chunks);

    let mut chunks = extended_webp_header(image, 0b0000_0010);
    chunks.extend(riff_chunk(*b"ANIM", &[0; 6]));
    chunks.extend(riff_chunk(*b"ANMF", &frame));
    webp_file(&chunks)
}

fn webp_file(chunks: &[u8]) -> Vec<u8> {
    riff_chunk(*b"RIFF", &[b"WEBP", chunks].concat())
}

/// Returns the chunk that starts a WebP with metadata or an animation, which its flags announce.
fn extended_webp_header(image: &DynamicImage, flags: u8) -> Vec<u8> {
    let mut header = vec![flags, 0, 0, 0];
    header.extend(webp_size(image));
    riff_chunk(*b"VP8X", &header)
}

/// Returns the image's width and height as a WebP stores them: each less one, in three bytes.
fn webp_size(image: &DynamicImage) -> Vec<u8> {
    [image.width(), image.height()]
        .iter()
        .flat_map(|side| (side - 1).to_le_bytes()[..3].to_vec())
        .collect()
}

/// Returns the chunk of the image's pixels, the only one of a plain WebP, after its 12-byte header.
fn webp_pixels(image: &DynamicImage) -> Vec<u8> {
    webp(image).split_off(12)
}

fn oversized_riff_chunk(name: [u8; 4]) -> Vec<u8> {
    [name, u32::MAX.to_le_bytes()].concat()
}

fn riff_chunk(name: [u8; 4], content: &[u8]) -> Vec<u8> {
    let length = u32::try_from(content.len()).unwrap();
    let mut chunk = [name, length.to_le_bytes()].concat();
    chunk.extend(content);
    if !content.len().is_multiple_of(2) {
        chunk.push(0);
    }
    chunk
}

/// Returns the header of a color profile for this color space, such as `RGB `, which is all that
/// WatchClub reads of one.
pub fn color_profile(color_space: [u8; 4]) -> Vec<u8> {
    let mut profile = vec![0; 128];
    profile[16..20].copy_from_slice(&color_space);
    profile
}

/// Returns an animated WebP: a red frame, then a blue one. The image crate can't write one, so ffmpeg
/// does.
pub fn animated_webp() -> Vec<u8> {
    let path = temporary_folder().with_extension("webp");
    let frames = "color=red:s=64x64:r=2:d=0.5[a];color=blue:s=64x64:r=2:d=0.5[b];[a][b]concat";
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", frames])
        .args(["-c:v", "libwebp_anim", "-lossless", "1"])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    let webp = std::fs::read(path).unwrap();
    assert!(webp.windows(4).any(|chunk| chunk == b"ANMF"));
    webp
}
