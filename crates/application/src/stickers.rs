use crate::framing::overlay;
use crate::manual::{above, upright};
use crate::mapping::invalid;
use contracts::Result;
use domain::{
    Asset, Clip, ClipId, Content, Corner, EditCommand, MediaKind, Speed, TimeCode, Timeline,
};
use uuid::Uuid;

const SIZE: f32 = 0.35;

pub(crate) fn placed(
    timeline: &Timeline,
    assets: &[Asset],
    asset: Uuid,
    (at, duration): (TimeCode, TimeCode),
) -> Result<Vec<EditCommand>> {
    let picture = assets
        .iter()
        .find(|own| *own.id.as_uuid() == asset)
        .ok_or_else(|| invalid("unknown media"))?;
    if picture.info.kind != MediaKind::Image {
        return Err(invalid("a sticker must be a picture"));
    }
    let content = Content::Asset {
        asset_id: picture.id,
        source_start: TimeCode::ZERO,
        speed: Speed::NORMAL,
    };
    let mut clip = Clip::new(ClipId::generate(), at, duration, content);
    let canvas = timeline.canvas();
    let canvas = (canvas.width, canvas.height);
    clip.transform = overlay(upright(picture), canvas, SIZE, Corner::TopRight);
    Ok(above(timeline, clip, "Pegatinas"))
}
