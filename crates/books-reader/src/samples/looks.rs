//! How a printed page looks once it has been through the world: scanned, photographed on a
//! table, or printed on a till's thermal paper.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, GrayImage, ImageFormat, Luma, Rgb, RgbImage, Rgba, RgbaImage};
use imageproc::filter::gaussian_blur_f32;
use imageproc::geometric_transformations::{
    Border, Interpolation, Projection, rotate_about_center, warp_into,
};
use imageproc::noise::gaussian_noise_mut;
use serde::{Deserialize, Serialize};

use super::Random;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    /// The page as it was drawn.
    Clean,
    /// Through a flatbed scanner: grey, a little turned, soft and speckled.
    Scanned,
    /// Photographed on a table: in perspective, unevenly lit and a little out of focus.
    Photographed,
    /// A till's thermal paper: faint, streaked and curling.
    Thermal,
}

impl Look {
    pub const ALL: [Look; 4] = [
        Look::Clean,
        Look::Scanned,
        Look::Photographed,
        Look::Thermal,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Look::Clean => "clean",
            Look::Scanned => "scanned",
            Look::Photographed => "photographed",
            Look::Thermal => "thermal",
        }
    }
}

/// The page in a look, encoded: a PNG for a clean page, a JPEG for the others, as scanners and
/// phones save them. The extension comes with it.
pub fn picture(page: &RgbImage, look: Look, random: &mut Random) -> (Vec<u8>, &'static str) {
    let seed = random.below(u64::MAX);
    match look {
        Look::Clean => (png(&DynamicImage::ImageRgb8(page.clone())), "png"),
        Look::Scanned => (
            jpeg(&DynamicImage::ImageLuma8(scanned(page, random, seed)), 75),
            "jpg",
        ),
        Look::Photographed => (
            jpeg(
                &DynamicImage::ImageRgb8(photographed(page, random, seed)),
                85,
            ),
            "jpg",
        ),
        Look::Thermal => (
            jpeg(&DynamicImage::ImageRgb8(thermal(page, random, seed)), 85),
            "jpg",
        ),
    }
}

fn png(picture: &DynamicImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    picture
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .expect("a picture in memory can always be encoded");
    bytes
}

fn jpeg(picture: &DynamicImage, quality: u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, quality)
        .encode_image(picture)
        .expect("a picture in memory can always be encoded");
    bytes
}

fn scanned(page: &RgbImage, random: &mut Random, seed: u64) -> GrayImage {
    let grey = DynamicImage::ImageRgb8(page.clone()).to_luma8();
    let angle = (random.between(-150, 150) as f32 / 100.0).to_radians();
    let turned = rotate_about_center(
        &grey,
        angle,
        Interpolation::Bilinear,
        Border::Constant(Luma([255])),
    );
    let mut soft = gaussian_blur_f32(&turned, 0.7);
    // A scanner's black is not quite black, nor its white quite white.
    for pixel in soft.pixels_mut() {
        pixel.0[0] = (24.0 + f32::from(pixel.0[0]) * 0.86) as u8;
    }
    gaussian_noise_mut(&mut soft, 0.0, 5.0, seed);
    soft
}

fn photographed(page: &RgbImage, random: &mut Random, seed: u64) -> RgbImage {
    let (width, height) = (page.width() as f32, page.height() as f32);
    let (canvas_width, canvas_height) = ((width * 1.3) as u32, (height * 1.2) as u32);
    let mut jitter = |size: f32| random.between(-50, 50) as f32 / 1000.0 * size;
    let (inset_x, inset_y) = (width * 0.15, height * 0.1);
    let to = [
        (inset_x + jitter(width), inset_y + jitter(height)),
        (inset_x + width + jitter(width), inset_y + jitter(height)),
        (
            inset_x + width + jitter(width),
            inset_y + height + jitter(height),
        ),
        (inset_x + jitter(width), inset_y + height + jitter(height)),
    ];
    let from = [(0.0, 0.0), (width, 0.0), (width, height), (0.0, height)];

    let paper = RgbaImage::from_fn(page.width(), page.height(), |x, y| {
        let Rgb([red, green, blue]) = *page.get_pixel(x, y);
        Rgba([red, green, blue, 255])
    });
    let mut placed = RgbaImage::new(canvas_width, canvas_height);
    if let Some(projection) = Projection::from_control_points(from, to) {
        warp_into(
            &paper,
            projection,
            Interpolation::Bilinear,
            Border::Constant(Rgba([0, 0, 0, 0])),
            &mut placed,
        );
    }

    // A wooden table under it, the light falling from the top left.
    let light_x = random.between(30, 70) as f32 / 100.0;
    let mut photo = RgbImage::from_fn(canvas_width, canvas_height, |x, y| {
        let (fx, fy) = (
            x as f32 / canvas_width as f32,
            y as f32 / canvas_height as f32,
        );
        let grain = ((fy * 90.0 + (fx * 7.0).sin() * 3.0).sin() * 8.0) as i32;
        let table = [118 + grain, 92 + grain, 70 + grain];
        let Rgba([red, green, blue, alpha]) = *placed.get_pixel(x, y);
        let alpha = f32::from(alpha) / 255.0;
        let lit = 0.72 + 0.3 * (1.0 - ((fx - light_x).abs() * 0.8 + fy * 0.5)).clamp(0.0, 1.0);
        let blend = |paper: u8, table: i32, warmth: f32| {
            let value = (f32::from(paper) * alpha + table as f32 * (1.0 - alpha)) * lit * warmth;
            value.clamp(0.0, 255.0) as u8
        };
        Rgb([
            blend(red, table[0], 1.0),
            blend(green, table[1], 0.97),
            blend(blue, table[2], 0.9),
        ])
    });
    photo = gaussian_blur_f32(&photo, 1.0);
    gaussian_noise_mut(&mut photo, 0.0, 4.0, seed);
    photo
}

fn thermal(page: &RgbImage, random: &mut Random, seed: u64) -> RgbImage {
    let (width, height) = page.dimensions();
    // Streaks where the print head ran faint.
    let streaks: Vec<(u32, u32)> = (0..random.between(2, 4))
        .map(|_| {
            let start = random.below(u64::from(width)) as u32;
            (start, start + random.between(2, 7) as u32)
        })
        .collect();
    let curl = random.between(2, 6) as f32;
    let period = height as f32 / (random.between(10, 20) as f32 / 10.0);

    let mut paper = RgbImage::from_fn(width, height, |x, y| {
        // The paper curls, so its lines wave a little from side to side.
        let shift = curl * (std::f32::consts::TAU * y as f32 / period).sin();
        let source = (x as f32 - shift).round().clamp(0.0, width as f32 - 1.0) as u32;
        let ink = 255.0 - f32::from(page.get_pixel(source, y).0[0]);
        let faint = if streaks
            .iter()
            .any(|(start, end)| (*start..*end).contains(&x))
        {
            0.3
        } else {
            0.55
        };
        let ink = ink * faint;
        Rgb([
            (248.0 - ink) as u8,
            (247.0 - ink) as u8,
            (241.0 - ink * 0.95) as u8,
        ])
    });
    paper = gaussian_blur_f32(&paper, 0.5);
    gaussian_noise_mut(&mut paper, 0.0, 4.0, seed);
    paper
}
