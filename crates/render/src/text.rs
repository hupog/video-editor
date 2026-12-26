use crate::fonts::{KitFonts, family_of, register};
use cosmic_text::fontdb::{Database, FaceInfo};
use cosmic_text::{
    Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight,
};
use domain::{StyleId, TextStyle, TimeCode, Title, Word};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;

const MAX_ROWS: usize = 8192;
const FONT: &[u8] = include_bytes!("../fonts/Poppins-Bold.ttf");
const USUAL_FAMILY: &str = "Poppins";
const SINGLE_WORD_RAISE: f32 = 0.04;
const CACHED: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub center_y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Look {
    Title,
    Block,
    SingleWord,
}

impl Look {
    fn size_and_position(self, style: &TextStyle) -> (f32, f32) {
        let (size, position) = match self {
            Self::Title => (0.085, 0.17),
            Self::Block => (0.068, style.caption_height),
            Self::SingleWord => (0.11, style.caption_height - SINGLE_WORD_RAISE),
        };
        (size * style.size, position)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Request {
    words: Vec<String>,
    highlighted: Option<usize>,
    look: Look,
    canvas: (u32, u32),
    style: TextStyle,
    family: Option<String>,
}

const fn color([red, green, blue]: [u8; 3]) -> Color {
    Color::rgb(red, green, blue)
}

pub struct TextEngine {
    fonts: FontSystem,
    glyphs: SwashCache,
    images: Vec<(Request, Arc<TextImage>)>,
    kit: KitFonts,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new(PathBuf::default())
    }
}

const SAMPLE: &str = "Ñandú 123";

pub(crate) fn can_draw(face: FaceInfo) -> bool {
    let drawing = || {
        let mut found = Database::new();
        found.load_font_data(FONT.to_vec());
        let mut engine = TextEngine {
            fonts: FontSystem::new_with_locale_and_db("en-US".into(), found),
            ..TextEngine::default()
        };
        let id = register(&mut engine.fonts, SAMPLE, face);
        if engine.fonts.get_font(id, Weight::BOLD).is_none() {
            return false;
        }
        let request = Request {
            words: vec![SAMPLE.into()],
            highlighted: None,
            look: Look::Title,
            canvas: (320, 320),
            style: TextStyle::default(),
            family: None,
        };
        let image = engine.rasterize(&request, &family_of(SAMPLE));
        image.pixels.iter().any(|value| *value > 0)
    };
    catch_unwind(AssertUnwindSafe(drawing)).unwrap_or(false)
}

fn usual_fonts() -> FontSystem {
    let mut fonts = FontSystem::new();
    fonts.db_mut().load_font_data(FONT.to_vec());
    fonts
}

impl TextEngine {
    pub fn new(fonts: PathBuf) -> Self {
        Self {
            fonts: usual_fonts(),
            glyphs: SwashCache::new(),
            images: Vec::new(),
            kit: KitFonts::new(fonts),
        }
    }

    pub fn title(
        &mut self,
        title: &Title,
        style: &TextStyle,
        canvas: (u32, u32),
    ) -> Arc<TextImage> {
        let family = self.family(style);
        self.image(Request {
            words: vec![title.text.clone()],
            highlighted: None,
            look: Look::Title,
            canvas,
            style: style.clone(),
            family,
        })
    }

    pub fn caption(
        &mut self,
        words: &[Word],
        (style, design): (&StyleId, &TextStyle),
        elapsed: TimeCode,
        canvas: (u32, u32),
    ) -> Arc<TextImage> {
        let current = words
            .partition_point(|word| word.start <= elapsed)
            .saturating_sub(1);
        let all = || words.iter().map(|word| word.text.clone()).collect();
        let (words, highlighted, look) = match style.as_str() {
            "karaoke" => (all(), Some(current), Look::Block),
            "word" => (
                words
                    .get(current)
                    .map(|word| word.text.clone())
                    .into_iter()
                    .collect(),
                None,
                Look::SingleWord,
            ),
            _ => (all(), None, Look::Block),
        };
        let family = self.family(design);
        self.image(Request {
            words,
            highlighted,
            look,
            canvas,
            style: design.clone(),
            family,
        })
    }

    fn family(&mut self, style: &TextStyle) -> Option<String> {
        let font = style.font.as_ref()?;
        self.kit.family(&mut self.fonts, &font.file)
    }

    fn image(&mut self, request: Request) -> Arc<TextImage> {
        let known = self.images.iter().find(|(known, _)| *known == request);
        if let Some((_, image)) = known {
            return Arc::clone(image);
        }
        if self.images.len() >= CACHED {
            self.images.clear();
        }
        let image = Arc::new(self.drawn(&request));
        self.images.push((request, Arc::clone(&image)));
        image
    }

    fn drawn(&mut self, request: &Request) -> TextImage {
        if let (Some(family), Some(font)) = (&request.family, &request.style.font) {
            let drawing = AssertUnwindSafe(|| self.rasterize(request, family));
            if let Ok(image) = catch_unwind(drawing) {
                return image;
            }
            tracing::warn!(font = font.name, "a damaged font was replaced");
            self.fonts = usual_fonts();
            self.glyphs = SwashCache::new();
            self.kit.refuse(&font.file);
        }
        self.rasterize(request, USUAL_FAMILY)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        clippy::cast_possible_wrap,
        reason = "canvas sizes are small positive integers"
    )]
    fn rasterize(&mut self, request: &Request, family: &str) -> TextImage {
        let (size, position) = request.look.size_and_position(&request.style);
        let short_side = request.canvas.0.min(request.canvas.1) as f32;
        let size = short_side * size;
        let outline = (size * 0.09).ceil() as usize;
        let width = (request.canvas.0 as f32 * 0.88).ceil();
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, size * 1.18));
        buffer.set_size(&mut self.fonts, Some(width), None);
        let base = Attrs::new()
            .family(Family::Name(family))
            .weight(Weight::BOLD)
            .color(color(request.style.fill));
        let spans: Vec<(String, Attrs<'_>)> = request
            .words
            .iter()
            .enumerate()
            .map(|(index, word)| {
                let attributes = if request.highlighted == Some(index) {
                    base.clone().color(color(request.style.accent))
                } else {
                    base.clone()
                };
                let space = if index == 0 { "" } else { " " };
                (format!("{space}{word}"), attributes)
            })
            .collect();
        buffer.set_rich_text(
            &mut self.fonts,
            spans
                .iter()
                .map(|(text, attributes)| (text.as_str(), attributes.clone())),
            &base,
            Shaping::Advanced,
            Some(Align::Center),
        );
        buffer.shape_until_scroll(&mut self.fonts, false);
        let bottom = buffer
            .layout_runs()
            .map(|run| run.line_top + run.line_height)
            .fold(1.0, f32::max);
        let columns = width as usize + outline * 2;
        let rows = (bottom.ceil() as usize + outline * 2).min(MAX_ROWS);
        let mut fill = vec![[0_u8; 4]; columns * rows];
        buffer.draw(
            &mut self.fonts,
            &mut self.glyphs,
            color(request.style.fill),
            |x, y, _, _, color| {
                let column = usize::try_from(x + outline as i32);
                let row = usize::try_from(y + outline as i32);
                let (Ok(column), Ok(row)) = (column, row) else {
                    return;
                };
                if column < columns && row < rows {
                    let pixel = &mut fill[row * columns + column];
                    if color.a() > pixel[3] {
                        *pixel = color.as_rgba();
                    }
                }
            },
        );
        TextImage {
            pixels: outlined(&fill, columns, outline),
            width: columns as u32,
            height: rows as u32,
            center_y: (request.canvas.1 as f32 * position) as i32,
        }
    }
}

fn outlined(fill: &[[u8; 4]], columns: usize, radius: usize) -> Vec<u8> {
    let rows = fill.len() / columns;
    let mut border = vec![0_u8; fill.len()];
    for down in 0..=radius * 2 {
        let distance = down.abs_diff(radius);
        let reach = (radius * radius - distance * distance).isqrt();
        for row in 0..rows {
            let Some(target) = (row + down).checked_sub(radius).filter(|row| *row < rows) else {
                continue;
            };
            let line = &fill[row * columns..(row + 1) * columns];
            for (column, pixel) in line.iter().enumerate().filter(|(_, pixel)| pixel[3] > 0) {
                let from = target * columns + column.saturating_sub(reach);
                let to = target * columns + (column + reach + 1).min(columns);
                for value in &mut border[from..to] {
                    *value = (*value).max(pixel[3]);
                }
            }
        }
    }
    fill.iter()
        .zip(border)
        .flat_map(|(pixel, border)| {
            let alpha = u16::from(pixel[3]);
            let shade = |value: u8| u8::try_from(u16::from(value) * alpha / 255).unwrap_or(u8::MAX);
            [
                shade(pixel[0]),
                shade(pixel[1]),
                shade(pixel[2]),
                border.max(pixel[3]),
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts::KitFontReader;
    use domain::FontReader;

    const CANVAS: (u32, u32) = (540, 960);

    fn words() -> Vec<Word> {
        ["Más", "señales"]
            .into_iter()
            .zip(0..)
            .map(|(text, index)| Word {
                text: text.into(),
                start: TimeCode::from_millis(index * 500),
                end: TimeCode::from_millis(index * 500 + 400),
            })
            .collect()
    }

    fn count(image: &TextImage, test: impl Fn(&[u8; 4]) -> bool) -> usize {
        image
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| test(pixel))
            .count()
    }

    #[test]
    fn captions_have_a_white_fill_and_a_dark_outline() {
        let mut engine = TextEngine::default();
        let style = StyleId::new("block");
        let image = engine.caption(
            &words(),
            (&style, &TextStyle::default()),
            TimeCode::ZERO,
            CANVAS,
        );
        assert!(count(&image, |pixel| *pixel == [255; 4]) > 500);
        assert!(count(&image, |pixel| *pixel == [0, 0, 0, 255]) > 500);
        assert!(count(&image, |pixel| pixel[3] == 0) > 500);
    }

    #[test]
    fn karaoke_highlights_the_spoken_word_and_images_are_reused() {
        let mut engine = TextEngine::default();
        let style = StyleId::new("karaoke");
        let at = |engine: &mut TextEngine, millis| {
            engine.caption(
                &words(),
                (&style, &TextStyle::default()),
                TimeCode::from_millis(millis),
                CANVAS,
            )
        };
        let first = at(&mut engine, 100);
        let same = at(&mut engine, 300);
        let second = at(&mut engine, 700);
        assert!(Arc::ptr_eq(&first, &same));
        assert_ne!(first.pixels, second.pixels);
        assert!(count(&first, |pixel| *pixel == [255, 213, 46, 255]) > 100);
    }

    #[test]
    fn long_titles_wrap_inside_the_canvas() {
        let mut engine = TextEngine::default();
        let title = |text: &str| Title {
            text: text.into(),
            style: StyleId::new("title"),
        };
        let short = engine.title(&title("Hola"), &TextStyle::default(), CANVAS);
        let long = engine.title(
            &title("Tres formas de cerrar el mes sin errores"),
            &TextStyle::default(),
            CANVAS,
        );
        assert!(long.height > short.height && long.width <= CANVAS.0);
    }

    fn twice_as_large() -> Vec<u8> {
        let mut font = FONT.to_vec();
        let tables = usize::from(u16::from_be_bytes([font[4], font[5]]));
        let head = (0..tables)
            .map(|index| 12 + index * 16)
            .find(|entry| &font[*entry..entry + 4] == b"head")
            .unwrap();
        let place = font[head + 8..head + 12].try_into().unwrap();
        let units = usize::try_from(u32::from_be_bytes(place)).unwrap() + 18;
        font[units..units + 2].copy_from_slice(&500_u16.to_be_bytes());
        font
    }

    fn written_with(file: &str) -> TextStyle {
        TextStyle {
            font: Some(domain::BrandFile {
                name: "Mía".into(),
                file: file.into(),
            }),
            ..TextStyle::default()
        }
    }

    fn drawn(engine: &mut TextEngine, style: &TextStyle) -> Arc<TextImage> {
        let title = Title {
            text: "Hola".into(),
            style: StyleId::new("title"),
        };
        engine.title(&title, style, CANVAS)
    }

    #[test]
    fn a_font_of_the_kit_wins_over_one_with_the_same_name() {
        let folder = tempfile::TempDir::new().unwrap();
        std::fs::write(folder.path().join("mine.ttf"), twice_as_large()).unwrap();
        let mut preview = TextEngine::new(folder.path().into());
        let mut export = TextEngine::new(folder.path().into());
        let usual = drawn(&mut preview, &TextStyle::default());
        let own = drawn(&mut preview, &written_with("mine.ttf"));
        assert!(count(&own, |pixel| pixel[3] > 0) > count(&usual, |pixel| pixel[3] > 0) * 2);
        assert_eq!(own, drawn(&mut export, &written_with("mine.ttf")));
        assert_eq!(usual, drawn(&mut preview, &TextStyle::default()));
    }

    #[test]
    fn a_missing_or_damaged_font_uses_the_built_in_one_until_it_is_back() {
        let folder = tempfile::TempDir::new().unwrap();
        let font = twice_as_large();
        for step in 1..40 {
            let mut broken = font.clone();
            let from = 300 + step * 97;
            for place in (from..broken.len()).step_by(step * 13) {
                broken[place] ^= 0xFF;
            }
            std::fs::write(folder.path().join(format!("{step}.ttf")), &broken).unwrap();
            let mut engine = TextEngine::new(folder.path().into());
            assert!(drawn(&mut engine, &written_with(&format!("{step}.ttf"))).height > 0);
            let _ = KitFontReader.font_name(&broken);
        }
        std::fs::write(folder.path().join("bad.ttf"), &font[..200]).unwrap();
        let mut engine = TextEngine::new(folder.path().into());
        let usual = drawn(&mut engine, &TextStyle::default());
        assert_eq!(drawn(&mut engine, &written_with("bad.ttf")), usual);
        assert_eq!(drawn(&mut engine, &written_with("late.ttf")), usual);
        std::fs::write(folder.path().join("late.ttf"), &font).unwrap();
        assert_ne!(drawn(&mut engine, &written_with("late.ttf")), usual);
    }

    #[test]
    fn only_real_fonts_have_a_name() {
        assert_eq!(
            KitFontReader.font_name(FONT).as_deref(),
            Some("Poppins Bold")
        );
        assert_eq!(KitFontReader.font_name(&FONT[..200]), None);
        assert_eq!(KitFontReader.font_name(b"<svg/>"), None);
    }
}
