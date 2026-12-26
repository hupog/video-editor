use crate::fonts::{KitFonts, family_of, register};
use crate::paint::{LARGEST_SIDE, Sheet, drawn_shape, filled_to, shadow_reach};
use crate::scene::LayerSource;
use cosmic_text::fontdb::{Database, FaceInfo};
use cosmic_text::{
    Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight,
};
use domain::{Reveal, Shape, StyleId, TextAlign, TextStyle, TimeCode, Word};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;

const FONT: &[u8] = include_bytes!("../fonts/Poppins-Bold.ttf");
const USUAL_FAMILY: &str = "Poppins";
const SINGLE_WORD_RAISE: f32 = 0.04;
const CACHED: usize = 64;
const KEPT_SHAPES: usize = 16;
const KEPT_BYTES: usize = 128 << 20;
const LINE: f32 = 1.18;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Arc<Vec<u8>>,
    pub center_x: i32,
    pub center_y: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Written<'a> {
    pub design: &'a TextStyle,
    pub reveal: Reveal,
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
    letters: Option<usize>,
}

impl Request {
    fn new(words: Vec<String>, look: Look, canvas: (u32, u32), style: &TextStyle) -> Self {
        Self {
            words,
            highlighted: None,
            look,
            canvas,
            style: style.clone(),
            family: None,
            letters: None,
        }
    }

    fn text(&self) -> String {
        let words = self.words.iter().enumerate();
        words.fold(String::new(), |text, (index, word)| {
            text + self.space_before(index) + word
        })
    }

    fn space_before(&self, index: usize) -> &'static str {
        if index == 0 {
            return "";
        }
        let limit = self.style.line_letters.map(usize::from);
        let Some(limit) = limit.filter(|_| self.look == Look::Block) else {
            return " ";
        };
        let mut used = 0;
        for (position, word) in self.words[..=index].iter().enumerate() {
            let length = word.chars().count();
            let breaks = used > 0 && used + 1 + length > limit;
            if position == index {
                return if breaks { "\n" } else { " " };
            }
            used = if breaks || used == 0 {
                length
            } else {
                used + 1 + length
            };
        }
        " "
    }

    fn revealing(mut self, reveal: Reveal) -> Self {
        self.letters = shown_letters(&self.text(), reveal);
        self
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "texts are short"
)]
fn shown_letters(text: &str, reveal: Reveal) -> Option<usize> {
    let share = |part: f32, count: usize| (part.clamp(0.0, 1.0) * count as f32).ceil() as usize;
    match reveal {
        Reveal::Everything => None,
        Reveal::Letters(part) => Some(share(part, text.chars().count())),
        Reveal::Words(part) => {
            let shown = share(part, text.split_whitespace().count());
            let mut seen = 0;
            let mut was_space = true;
            let hidden = text.chars().position(|letter| {
                let is_space = letter.is_whitespace();
                seen += usize::from(was_space && !is_space);
                was_space = is_space;
                seen > shown
            });
            Some(hidden.unwrap_or(usize::MAX))
        }
    }
}

const fn color([red, green, blue]: [u8; 3]) -> Color {
    Color::rgb(red, green, blue)
}

fn keep_within<Known>(images: &mut Vec<(Known, Arc<TextImage>)>, most: usize) {
    let mut used = 0;
    let kept = images.iter().rev().take_while(|(_, image)| {
        used += image.pixels.len();
        used <= most
    });
    let gone = images.len() - kept.count().max(1);
    images.drain(..gone);
}

type SizedShape = (Shape, (u32, u32));

pub struct TextEngine {
    fonts: FontSystem,
    glyphs: SwashCache,
    images: Vec<(Request, Arc<TextImage>)>,
    shapes: Vec<(SizedShape, Arc<TextImage>)>,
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
        let words = vec![SAMPLE.into()];
        let request = Request::new(words, Look::Title, (320, 320), &TextStyle::default());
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
            shapes: Vec::new(),
            kit: KitFonts::new(fonts),
        }
    }

    pub fn title(
        &mut self,
        text: &str,
        written: Written<'_>,
        canvas: (u32, u32),
    ) -> Arc<TextImage> {
        let words = vec![text.to_owned()];
        let request = Request::new(words, Look::Title, canvas, written.design);
        self.image(request.revealing(written.reveal))
    }

    pub fn caption(
        &mut self,
        words: &[Word],
        (style, written): (&StyleId, Written<'_>),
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
        let request = Request {
            highlighted,
            ..Request::new(words, look, canvas, written.design)
        };
        self.image(request.revealing(written.reveal))
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "canvas sizes are small positive integers"
    )]
    pub fn layer(
        &mut self,
        source: &LayerSource<'_>,
        usual: &TextStyle,
        canvas: (u32, u32),
    ) -> Option<Arc<TextImage>> {
        match source {
            LayerSource::Title {
                text,
                design,
                reveal,
                rolled,
            } => {
                let written = Written {
                    design: design.unwrap_or(usual),
                    reveal: *reveal,
                };
                let image = self.title(text, written, canvas);
                let Some(progress) = rolled else {
                    return Some(image);
                };
                let (height, own) = (canvas.1 as f32, image.height as f32);
                let below = height + own / 2.0;
                let center_y = (below - (height + own) * progress).round() as i32;
                Some(Arc::new(TextImage {
                    center_y,
                    ..TextImage::clone(&image)
                }))
            }
            LayerSource::Caption {
                words,
                style,
                elapsed,
                design,
                reveal,
            } => {
                let written = Written {
                    design: design.unwrap_or(usual),
                    reveal: *reveal,
                };
                Some(self.caption(words, (style, written), *elapsed, canvas))
            }
            LayerSource::Shape { shape, filled } => {
                let image = self.shape(shape, canvas);
                let Some(progress) = filled else {
                    return Some(image);
                };
                let pixels = filled_to(&image.pixels, image.width as usize, *progress);
                Some(Arc::new(TextImage {
                    pixels: Arc::new(pixels),
                    ..TextImage::clone(&image)
                }))
            }
            _ => None,
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "pictures have at most 8192 pixels a side"
    )]
    fn shape(&mut self, shape: &Shape, canvas: (u32, u32)) -> Arc<TextImage> {
        let known = self
            .shapes
            .iter()
            .find(|((known, size), _)| known == shape && *size == canvas);
        if let Some((_, image)) = known {
            return Arc::clone(image);
        }
        if self.shapes.len() >= KEPT_SHAPES {
            self.shapes.remove(0);
        }
        let sheet = drawn_shape(shape, canvas);
        let image = Arc::new(TextImage {
            width: sheet.columns as u32,
            height: (sheet.pixels.len() / sheet.columns) as u32,
            pixels: Arc::new(sheet.bytes()),
            center_x: (canvas.0 / 2) as i32,
            center_y: (canvas.1 / 2) as i32,
        });
        self.shapes
            .push(((shape.clone(), canvas), Arc::clone(&image)));
        keep_within(&mut self.shapes, KEPT_BYTES);
        image
    }

    fn family(&mut self, style: &TextStyle) -> Option<String> {
        let font = style.font.as_ref()?;
        self.kit.family(&mut self.fonts, &font.file)
    }

    fn image(&mut self, request: Request) -> Arc<TextImage> {
        let request = Request {
            family: self.family(&request.style),
            ..request
        };
        let known = self.images.iter().find(|(known, _)| *known == request);
        if let Some((_, image)) = known {
            return Arc::clone(image);
        }
        if self.images.len() >= CACHED {
            self.images.clear();
        }
        let image = Arc::new(self.drawn(&request));
        self.images.push((request, Arc::clone(&image)));
        keep_within(&mut self.images, KEPT_BYTES);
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
        let style = &request.style;
        let (size, position) = request.look.size_and_position(style);
        let short_side = request.canvas.0.min(request.canvas.1) as f32;
        let size = short_side * size;
        let outline = (size * style.outline_width).ceil() as usize;
        let around = style.background.map_or(0.0, |own| own.padding * size);
        let cast = style.shadow.map_or(0, |own| shadow_reach(&own, size));
        let margin = (outline + cast).max(around.ceil() as usize);
        let width = (request.canvas.0 as f32 * 0.88).ceil();
        let buffer = self.laid_out(request, family, size, width);
        let mut area = ([width, 0.0], [0.0, 1.0_f32]);
        for run in buffer.layout_runs() {
            let edges = run
                .glyphs
                .iter()
                .fold((width, 0.0_f32), |(from, to), glyph| {
                    (from.min(glyph.x), to.max(glyph.x + glyph.w))
                });
            area.0[0] = area.0[0].min(edges.0);
            area.1[0] = area.1[0].max(edges.1);
            area.1[1] = area.1[1].max(run.line_top + run.line_height);
        }
        area.0[0] = area.0[0].min(area.1[0]).max(0.0);
        area.1[0] -= area.0[0];
        let margin = margin.min(LARGEST_SIDE.saturating_sub(width as usize) / 2);
        let columns = width as usize + margin * 2;
        let rows = (area.1[1].ceil() as usize + margin * 2).min(LARGEST_SIDE);
        let fill = self.filled(&buffer, request, (columns, rows), margin);
        let mut sheet = Sheet {
            columns,
            pixels: fill,
        }
        .outlined(style.outline, outline);
        if let Some(shadow) = &style.shadow {
            sheet = sheet.shaded(shadow, size);
        }
        let edge = margin as f32;
        if let Some(backdrop) = &style.background {
            let place = [area.0[0] + edge, edge];
            sheet = sheet.boxed((place, area.1), backdrop, size);
        }
        let mut center_x = (request.canvas.0 / 2) as i32;
        if style.align != TextAlign::Center {
            let from = (area.0[0] as usize).min(columns - 1);
            let to = (area.0[0] + area.1[0]).ceil() as usize + margin * 2;
            let to = to.clamp(from + 1, columns);
            center_x += (from + to) as i32 / 2 - columns as i32 / 2;
            sheet = sheet.cropped(from, to);
        }
        TextImage {
            width: sheet.columns as u32,
            height: rows as u32,
            pixels: Arc::new(sheet.bytes()),
            center_x,
            center_y: (request.canvas.1 as f32 * position) as i32,
        }
    }

    fn laid_out(&mut self, request: &Request, family: &str, size: f32, width: f32) -> Buffer {
        let style = &request.style;
        let line = LINE * style.line_spacing;
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, size * line));
        buffer.set_size(&mut self.fonts, Some(width), None);
        let mut base = Attrs::new()
            .family(Family::Name(family))
            .weight(Weight::BOLD)
            .color(color(style.fill));
        if style.letter_spacing != 0.0 {
            base = base.letter_spacing(style.letter_spacing);
        }
        let mut spans: Vec<(String, Attrs<'_>)> = Vec::with_capacity(request.words.len() + 1);
        for (index, word) in request.words.iter().enumerate() {
            let attributes = if request.highlighted == Some(index) {
                base.clone().color(color(style.accent))
            } else {
                base.clone()
            };
            let space = request.space_before(index);
            let written = format!("{space}{word}");
            match written.split_once('\n') {
                Some((first, rest)) if request.look == Look::Title => {
                    let small = size * style.rest_size;
                    let smaller = Metrics::new(small, small * line);
                    spans.push((format!("{first}\n"), attributes.clone()));
                    spans.push((rest.into(), attributes.metrics(smaller)));
                }
                _ => spans.push((written, attributes)),
            }
        }
        let align = match style.align {
            TextAlign::Left => Align::Left,
            TextAlign::Center => Align::Center,
            TextAlign::Right => Align::Right,
        };
        buffer.set_rich_text(
            &mut self.fonts,
            spans
                .iter()
                .map(|(text, attributes)| (text.as_str(), attributes.clone())),
            &base,
            Shaping::Advanced,
            Some(align),
        );
        buffer.shape_until_scroll(&mut self.fonts, false);
        buffer
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "canvas sizes are small positive integers"
    )]
    fn filled(
        &mut self,
        buffer: &Buffer,
        request: &Request,
        (columns, rows): (usize, usize),
        margin: usize,
    ) -> Vec<[u8; 4]> {
        let mut fill = vec![[0_u8; 4]; columns * rows];
        let usual = color(request.style.fill);
        let mut starts = Vec::new();
        if request.letters.is_some() {
            let mut start = 0;
            for line in &buffer.lines {
                starts.push(start);
                start += line.text().chars().count() + 1;
            }
        }
        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                let is_shown = request.letters.is_none_or(|letters| {
                    let start = starts.get(run.line_i).copied().unwrap_or(0);
                    let before = run.text.get(..glyph.start).map_or(0, |b| b.chars().count());
                    start + before < letters
                });
                if !is_shown {
                    continue;
                }
                let placed = glyph.physical((0.0, 0.0), 1.0);
                let (left, top) = (placed.x + margin as i32, placed.y + margin as i32);
                let own = glyph.color_opt.unwrap_or(usual);
                self.glyphs
                    .with_pixels(&mut self.fonts, placed.cache_key, own, |x, y, color| {
                        let column = usize::try_from(left + x);
                        let row = usize::try_from(top + run.line_y as i32 + y);
                        let (Ok(column), Ok(row)) = (column, row) else {
                            return;
                        };
                        if column < columns && row < rows {
                            let pixel = &mut fill[row * columns + column];
                            if color.a() > pixel[3] {
                                *pixel = color.as_rgba();
                            }
                        }
                    });
            }
        }
        fill
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts::KitFontReader;
    use domain::FontReader;

    const CANVAS: (u32, u32) = (540, 960);

    fn usual(design: &TextStyle) -> Written<'_> {
        Written {
            design,
            reveal: Reveal::Everything,
        }
    }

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
            (&style, usual(&TextStyle::default())),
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
                (&style, usual(&TextStyle::default())),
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

    fn heavy() -> TextStyle {
        TextStyle {
            size: 2.5,
            outline_width: 0.3,
            shadow: Some(domain::TextShadow {
                color: [0; 3],
                opacity: 1.0,
                distance: 1.0,
                blur: 1.0,
                angle: 45.0,
            }),
            ..TextStyle::default()
        }
    }

    #[test]
    fn a_design_never_makes_a_picture_that_the_graphics_card_refuses() {
        let mut engine = TextEngine::default();
        for canvas in [(8192, 4320), (2, 8192)] {
            let image = engine.title("Hola", usual(&heavy()), canvas);
            assert!((1..=8192).contains(&image.width), "{}", image.width);
            assert!((1..=8192).contains(&image.height), "{}", image.height);
        }
        let design = TextStyle {
            outline_width: 0.0,
            align: TextAlign::Left,
            ..TextStyle::default()
        };
        for text in ["", "\n"] {
            let image = engine.title(text, usual(&design), CANVAS);
            assert!(image.width > 0 && image.height > 0);
        }
    }

    #[test]
    fn the_latest_pictures_are_kept_within_a_limit_of_memory() {
        let picture = |bytes| {
            Arc::new(TextImage {
                width: 1,
                height: 1,
                pixels: Arc::new(vec![0; bytes]),
                center_x: 0,
                center_y: 0,
            })
        };
        let mut images = Vec::new();
        for number in 0..10 {
            images.push((number, picture(400)));
            keep_within(&mut images, 1000);
        }
        let kept: Vec<_> = images.iter().map(|(number, _)| *number).collect();
        assert_eq!(kept, [8, 9]);
        images.push((10, picture(5000)));
        keep_within(&mut images, 1000);
        assert_eq!((images.len(), images[0].0), (1, 10));
    }

    #[test]
    fn long_titles_wrap_inside_the_canvas() {
        let mut engine = TextEngine::default();
        let design = TextStyle::default();
        let short = engine.title("Hola", usual(&design), CANVAS);
        let long = "Tres formas de cerrar el mes sin errores";
        let long = engine.title(long, usual(&design), CANVAS);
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
        engine.title("Hola", usual(style), CANVAS)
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
