use cosmic_text::{FontSystem, fontdb};
use domain::FontReader;
use fontdb::{Database, FaceInfo, Source, Stretch, Style};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

pub(crate) struct KitFonts {
    folder: PathBuf,
    known: HashMap<String, bool>,
}

fn only_face(data: Vec<u8>) -> Option<FaceInfo> {
    let mut found = Database::new();
    let ids = found.load_font_source(Source::Binary(Arc::new(data)));
    let [id] = ids[..] else {
        return None;
    };
    found.face(id).cloned()
}

pub(crate) fn family_of(file: &str) -> String {
    format!("kit {file}")
}

pub(crate) fn register(fonts: &mut FontSystem, file: &str, face: FaceInfo) -> fontdb::ID {
    let language = fontdb::Language::English_UnitedStates;
    fonts.db_mut().push_face_info(FaceInfo {
        families: vec![(family_of(file), language)],
        post_script_name: family_of(file),
        style: Style::Normal,
        stretch: Stretch::Normal,
        monospaced: false,
        ..face
    })
}

impl KitFonts {
    pub(crate) fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            known: HashMap::new(),
        }
    }

    pub(crate) fn family(&mut self, fonts: &mut FontSystem, file: &str) -> Option<String> {
        if let Some(is_usable) = self.known.get(file) {
            return is_usable.then(|| family_of(file));
        }
        let data = std::fs::read(self.folder.join(file)).ok()?;
        let face = only_face(data);
        self.known.insert(file.to_owned(), face.is_some());
        let Some(face) = face else {
            tracing::warn!(file, "a font of the brand is damaged");
            return None;
        };
        register(fonts, file, face);
        Some(family_of(file))
    }

    pub(crate) fn refuse(&mut self, file: &str) {
        self.known.retain(|_, is_usable| !*is_usable);
        self.known.insert(file.to_owned(), false);
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct KitFontReader;

fn shown_name(face: &FaceInfo) -> Option<String> {
    let (family, _) = face.families.first()?;
    let style = face
        .post_script_name
        .split_once('-')
        .map(|(_, style)| style);
    Some(match style {
        Some(style) if style != "Regular" => format!("{family} {style}"),
        _ => family.clone(),
    })
}

impl FontReader for KitFontReader {
    fn font_name(&self, data: &[u8]) -> Option<String> {
        let face = only_face(data.to_vec())?;
        let name = shown_name(&face)?;
        crate::text::can_draw(face).then_some(name)
    }
}
