use super::{caption_look, caption_style, text_style, text_style_from};
use contracts::{
    BrandColorDto, BrandFileDto, BrandFileKindDto, BrandKitDto, BrandTemplateDto, CornerDto,
};
use domain::{BrandColor, BrandFile, BrandFileKind, BrandKit, BrandTemplate, Corner};

pub(crate) fn file(file: &BrandFile) -> BrandFileDto {
    BrandFileDto {
        name: file.name.clone(),
        file: file.file.clone(),
    }
}

pub(crate) fn file_from(file: BrandFileDto) -> BrandFile {
    BrandFile {
        name: file.name,
        file: file.file,
    }
}

pub(crate) const fn kind_from(kind: BrandFileKindDto) -> BrandFileKind {
    match kind {
        BrandFileKindDto::Font => BrandFileKind::Font,
        BrandFileKindDto::Logo => BrandFileKind::Logo,
        BrandFileKindDto::Clip => BrandFileKind::Clip,
    }
}

const fn corner(corner: Corner) -> CornerDto {
    match corner {
        Corner::TopLeft => CornerDto::TopLeft,
        Corner::TopRight => CornerDto::TopRight,
        Corner::BottomLeft => CornerDto::BottomLeft,
        Corner::BottomRight => CornerDto::BottomRight,
    }
}

const fn corner_from(corner: CornerDto) -> Corner {
    match corner {
        CornerDto::TopLeft => Corner::TopLeft,
        CornerDto::TopRight => Corner::TopRight,
        CornerDto::BottomLeft => Corner::BottomLeft,
        CornerDto::BottomRight => Corner::BottomRight,
    }
}

pub(crate) fn kit(kit: &BrandKit) -> BrandKitDto {
    BrandKitDto {
        name: kit.name.clone(),
        colors: kit
            .colors
            .iter()
            .map(|color| BrandColorDto {
                name: color.name.clone(),
                value: color.value,
            })
            .collect(),
        fonts: kit.fonts.iter().map(file).collect(),
        logos: kit.logos.iter().map(file).collect(),
        corner: corner(kit.corner),
        logo_size: kit.logo_size,
        intro: kit.intro.as_ref().map(file),
        outro: kit.outro.as_ref().map(file),
        templates: kit
            .templates
            .iter()
            .map(|template| BrandTemplateDto {
                name: template.name.clone(),
                style: text_style(&template.style),
                captions: caption_look(&template.captions),
            })
            .collect(),
    }
}

pub(crate) fn kit_from(kit: BrandKitDto) -> BrandKit {
    BrandKit {
        name: kit.name.trim().into(),
        colors: kit
            .colors
            .into_iter()
            .map(|color| BrandColor {
                name: color.name,
                value: color.value,
            })
            .collect(),
        fonts: kit.fonts.into_iter().map(file_from).collect(),
        logos: kit.logos.into_iter().map(file_from).collect(),
        corner: corner_from(kit.corner),
        logo_size: kit.logo_size,
        intro: kit.intro.map(file_from),
        outro: kit.outro.map(file_from),
        templates: kit
            .templates
            .into_iter()
            .map(|template| BrandTemplate {
                name: template.name,
                style: text_style_from(template.style),
                captions: caption_style(template.captions),
            })
            .collect(),
    }
}
