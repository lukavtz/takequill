use fontdue::layout::{CoordinateSystem, Layout, LayoutSettings, TextStyle};
use fontdue::{Font, FontSettings};
use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};

use crate::error::{AppError, AppResult};
use crate::project::{Effect, Rect};

const MAX_OUTPUT_WIDTH: u32 = 1920;
const MAX_OUTPUT_HEIGHT: u32 = 1080;
const FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/NotoSans-VF.ttf");

pub fn output_dimensions(width: u32, height: u32) -> AppResult<(u32, u32)> {
    if width == 0 || height == 0 || width > 16_384 || height > 16_384 {
        return Err(AppError::new(
            "unsupported_frame_size",
            "source frame dimensions must be from 1 to 16384 pixels",
        ));
    }
    let scale = (MAX_OUTPUT_WIDTH as f64 / width as f64)
        .min(MAX_OUTPUT_HEIGHT as f64 / height as f64)
        .min(1.0);
    let even = |value: f64| ((value.floor() as u32).max(2)) & !1;
    Ok((even(width as f64 * scale), even(height as f64 * scale)))
}

pub fn compose_png(png_bytes: &[u8], effects: &[Effect], montage_ms: u64) -> AppResult<RgbaImage> {
    let decoded = image::load_from_memory_with_format(png_bytes, image::ImageFormat::Png)
        .map_err(|_| AppError::io("invalid_frame", "decoded frame was not a valid PNG"))?;
    let rgba = decoded.to_rgba8();
    compose_rgba(&rgba, rgba.width(), rgba.height(), effects, montage_ms)
}

pub fn compose_rgba(
    pixels: &[u8],
    width: u32,
    height: u32,
    effects: &[Effect],
    montage_ms: u64,
) -> AppResult<RgbaImage> {
    compose_rgba_owned(pixels.to_vec(), width, height, effects, montage_ms)
}

pub fn compose_rgba_owned(
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    effects: &[Effect],
    montage_ms: u64,
) -> AppResult<RgbaImage> {
    let expected_len = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .and_then(|bytes| usize::try_from(bytes).ok());
    if expected_len != Some(pixels.len()) {
        return Err(AppError::new(
            "invalid_frame",
            "RGBA frame buffer length does not match dimensions",
        ));
    }
    let mut image = RgbaImage::from_raw(width, height, pixels)
        .ok_or_else(|| AppError::io("invalid_frame", "RGBA frame dimensions are invalid"))?;
    let (output_width, output_height) = output_dimensions(image.width(), image.height())?;

    // Apply each active privacy mask in source coordinates before any zoom or resize.
    for effect in effects {
        if let Effect::Mask {
            start_ms,
            end_ms,
            rect,
            color,
        } = effect
        {
            if active(*start_ms, *end_ms, montage_ms) {
                fill_rect(&mut image, *rect, parse_color(color)?);
            }
        }
    }

    if let Some((rect, scale)) = effects.iter().find_map(|effect| match effect {
        Effect::Zoom {
            start_ms,
            end_ms,
            rect,
            scale,
        } if active(*start_ms, *end_ms, montage_ms) => Some((*rect, *scale)),
        _ => None,
    }) {
        image = crop_zoom(image, rect, scale);
    }

    let resized = if image.dimensions() == (output_width, output_height) {
        image
    } else {
        imageops::resize(&image, output_width, output_height, FilterType::Lanczos3)
    };
    let mut canvas = if resized.pixels().all(|pixel| pixel[3] == 255) {
        resized
    } else {
        let mut opaque = RgbaImage::from_pixel(output_width, output_height, Rgba([0, 0, 0, 255]));
        for (destination, source) in opaque.pixels_mut().zip(resized.pixels()) {
            let alpha = u16::from(source[3]);
            for channel in 0..3 {
                destination[channel] = ((u16::from(source[channel]) * alpha + 127) / 255) as u8;
            }
        }
        opaque
    };

    for effect in effects {
        if let Effect::Caption {
            start_ms,
            end_ms,
            text,
            x,
            y,
        } = effect
        {
            if active(*start_ms, *end_ms, montage_ms) {
                draw_caption(&mut canvas, text, *x, *y)?;
            }
        }
    }

    // Repeat masks after transform so rounding, cropping, and resampling cannot
    // leave a visible source edge inside the requested output privacy region.
    for effect in effects {
        if let Effect::Mask {
            start_ms,
            end_ms,
            rect,
            color,
        } = effect
        {
            if active(*start_ms, *end_ms, montage_ms) {
                fill_rect(&mut canvas, *rect, parse_color(color)?);
            }
        }
    }
    Ok(canvas)
}

fn active(start_ms: u64, end_ms: u64, time_ms: u64) -> bool {
    time_ms >= start_ms && time_ms < end_ms
}

fn rect_pixels(width: u32, height: u32, rect: Rect) -> (u32, u32, u32, u32) {
    let left = (rect.x * width as f32).floor().clamp(0.0, width as f32) as u32;
    let top = (rect.y * height as f32).floor().clamp(0.0, height as f32) as u32;
    let right = ((rect.x + rect.width) * width as f32)
        .ceil()
        .clamp(left as f32, width as f32) as u32;
    let bottom = ((rect.y + rect.height) * height as f32)
        .ceil()
        .clamp(top as f32, height as f32) as u32;
    (
        left,
        top,
        right.saturating_sub(left),
        bottom.saturating_sub(top),
    )
}

fn fill_rect(image: &mut RgbaImage, rect: Rect, color: Rgba<u8>) {
    let (x, y, width, height) = rect_pixels(image.width(), image.height(), rect);
    for row in y..y.saturating_add(height) {
        for column in x..x.saturating_add(width) {
            image.put_pixel(column, row, color);
        }
    }
}

fn crop_zoom(image: RgbaImage, rect: Rect, scale: f32) -> RgbaImage {
    let width = image.width();
    let height = image.height();
    let (rect_x, rect_y, rect_width, rect_height) = rect_pixels(width, height, rect);
    let center_x = rect_x as f32 + rect_width as f32 / 2.0;
    let center_y = rect_y as f32 + rect_height as f32 / 2.0;
    let crop_width = (rect_width as f32 / scale).max(1.0).min(width as f32);
    let crop_height = (rect_height as f32 / scale).max(1.0).min(height as f32);
    let left = (center_x - crop_width / 2.0)
        .floor()
        .clamp(0.0, width.saturating_sub(crop_width.ceil() as u32) as f32) as u32;
    let top = (center_y - crop_height / 2.0)
        .floor()
        .clamp(0.0, height.saturating_sub(crop_height.ceil() as u32) as f32) as u32;
    let crop_width = crop_width.ceil().max(1.0) as u32;
    let crop_height = crop_height.ceil().max(1.0) as u32;
    imageops::crop_imm(&image, left, top, crop_width, crop_height).to_image()
}

fn parse_color(hex: &str) -> AppResult<Rgba<u8>> {
    let value = u32::from_str_radix(&hex[1..], 16)
        .map_err(|_| AppError::io("invalid_project", "mask color is not valid hexadecimal"))?;
    Ok(Rgba([
        ((value >> 16) & 0xFF) as u8,
        ((value >> 8) & 0xFF) as u8,
        (value & 0xFF) as u8,
        255,
    ]))
}

fn draw_caption(image: &mut RgbaImage, text: &str, x: f32, y: f32) -> AppResult<()> {
    let font = Font::from_bytes(FONT_BYTES, FontSettings::default()).map_err(|_| {
        AppError::io(
            "caption_font_invalid",
            "bundled caption font could not be loaded",
        )
    })?;
    let scale = (image.width().min(image.height()) as f32 * 0.045).clamp(18.0, 56.0);
    let x_px = (x * image.width() as f32).round();
    let y_px = (y * image.height() as f32).round();
    let mut layout = Layout::new(CoordinateSystem::PositiveYDown);
    layout.reset(&LayoutSettings {
        x: x_px,
        y: y_px,
        max_width: Some(image.width() as f32 - x_px.max(0.0)),
        max_height: Some(image.height() as f32 - y_px.max(0.0)),
        wrap_hard_breaks: true,
        ..LayoutSettings::default()
    });
    layout.append(&[&font], &TextStyle::new(text, scale, 0));
    for glyph in layout.glyphs() {
        let (metrics, coverage) = font.rasterize_config(glyph.key);
        draw_glyph(
            image,
            glyph.x.round() as i32,
            glyph.y.round() as i32,
            metrics.width,
            metrics.height,
            &coverage,
            [0, 0, 0, 220],
        );
        draw_glyph(
            image,
            glyph.x.round() as i32 - 1,
            glyph.y.round() as i32 - 1,
            metrics.width,
            metrics.height,
            &coverage,
            [255, 255, 255, 255],
        );
    }
    Ok(())
}

fn draw_glyph(
    image: &mut RgbaImage,
    x: i32,
    y: i32,
    width: usize,
    height: usize,
    coverage: &[u8],
    color: [u8; 4],
) {
    for row in 0..height {
        for column in 0..width {
            let Some(&opacity) = coverage.get(row * width + column) else {
                continue;
            };
            let target_x = x + column as i32;
            let target_y = y + row as i32;
            if target_x < 0
                || target_y < 0
                || target_x >= image.width() as i32
                || target_y >= image.height() as i32
            {
                continue;
            }
            let alpha = (u16::from(opacity) * u16::from(color[3]) / 255) as u8;
            let pixel = image.get_pixel_mut(target_x as u32, target_y as u32);
            *pixel = blend(*pixel, Rgba([color[0], color[1], color[2], alpha]));
        }
    }
}

fn blend(background: Rgba<u8>, foreground: Rgba<u8>) -> Rgba<u8> {
    let alpha = u32::from(foreground[3]);
    let inverse = 255 - alpha;
    let channel = |index: usize| {
        ((u32::from(foreground[index]) * alpha + u32::from(background[index]) * inverse) / 255)
            as u8
    };
    Rgba([channel(0), channel(1), channel(2), 255])
}

#[cfg(test)]
mod tests {
    use super::{compose_rgba, compose_rgba_owned};

    #[test]
    fn owned_capture_path_matches_borrowed_and_keeps_transparency_black() {
        let frame = vec![
            255, 0, 0, 0, 10, 20, 30, 255, 0, 0, 255, 128, 40, 50, 60, 255,
        ];
        let borrowed = compose_rgba(&frame, 2, 2, &[], 0).unwrap();
        let owned = compose_rgba_owned(frame, 2, 2, &[], 0).unwrap();
        assert_eq!(borrowed, owned);
        assert_eq!(owned.get_pixel(0, 0).0, [0, 0, 0, 255]);
        assert_eq!(owned.get_pixel(1, 0).0, [10, 20, 30, 255]);
        assert_eq!(owned.get_pixel(0, 1).0, [0, 0, 128, 255]);
    }
}
