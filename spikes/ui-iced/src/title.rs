use cosmic_text::{Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache};

pub fn rasterize(text: &str, width: u32, height: u32) -> Vec<u8> {
    let mut fonts = FontSystem::new();
    let mut cache = SwashCache::new();
    let size = height as f32 / 14.0;
    let mut buffer = Buffer::new(&mut fonts, Metrics::new(size, size * 1.2));
    buffer.set_size(&mut fonts, Some(width as f32), Some(height as f32));
    buffer.set_text(
        &mut fonts,
        text,
        &Attrs::new().family(Family::SansSerif),
        Shaping::Advanced,
        Some(Align::Center),
    );
    buffer.shape_until_scroll(&mut fonts, false);
    let mut pixels = vec![0_u8; (width * height * 4) as usize];
    let top = (height as f32 * 0.8) as i32;
    buffer.draw(
        &mut fonts,
        &mut cache,
        Color::rgb(255, 221, 64),
        |x, y, w, h, color| {
            for row in 0..h as i32 {
                for column in 0..w as i32 {
                    let (px, py) = (x + column, y + row + top);
                    if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                        continue;
                    }
                    let index = ((py as u32 * width + px as u32) * 4) as usize;
                    if color.a() >= pixels[index + 3] {
                        pixels[index..index + 4].copy_from_slice(&[
                            color.r(),
                            color.g(),
                            color.b(),
                            color.a(),
                        ]);
                    }
                }
            }
        },
    );
    pixels
}
