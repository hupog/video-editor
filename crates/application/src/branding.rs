use crate::framing::overlay;
use crate::manual::{add_track, place_asset};
use crate::mapping;
use contracts::Result;
use domain::{
    Asset, AssetCatalog, BrandKit, Canvas, Clip, ClipId, Content, EditCommand, MediaKind,
    Placement, Speed, StyleId, TextStyle, TimeCode, Timeline, Track, TrackId, TrackKind, Transform,
};
use std::path::Path;

const LOGO_TRACK: &str = "Marca";

#[derive(Clone, Debug, Default)]
pub(crate) struct Owned {
    logos: Vec<Asset>,
    clips: Vec<Asset>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Media {
    pub(crate) logo: Option<Asset>,
    pub(crate) intro: Option<Asset>,
    pub(crate) outro: Option<Asset>,
}

pub(crate) fn is_owned(asset: &Asset, folder: &Path) -> bool {
    asset.path.parent() == Some(folder)
}

pub(crate) fn is_logo_track(track: &Track) -> bool {
    track.name == LOGO_TRACK
}

fn shows(clip: &Clip, assets: &[Asset]) -> bool {
    let Content::Asset { asset_id, .. } = &clip.content else {
        return false;
    };
    assets.iter().any(|asset| asset.id == *asset_id)
}

impl Owned {
    pub(crate) fn among(assets: &[Asset], folder: &Path) -> Self {
        let own = assets.iter().filter(|asset| is_owned(asset, folder));
        let (logos, clips) = own
            .cloned()
            .partition(|asset| asset.info.kind == MediaKind::Image);
        Self { logos, clips }
    }

    fn logos_of<'a>(
        &'a self,
        timeline: &'a Timeline,
    ) -> impl Iterator<Item = (&'a Track, &'a Clip)> {
        timeline
            .clips()
            .filter(|(_, clip)| shows(clip, &self.logos))
    }

    pub(crate) fn body(&self, timeline: &Timeline) -> Option<(TimeCode, TimeCode)> {
        let end = timeline
            .clips()
            .filter(|(_, clip)| !shows(clip, &self.logos))
            .map(|(_, clip)| clip.end())
            .max()?;
        let bookends: Vec<_> = timeline
            .clips()
            .filter(|(track, clip)| track.kind == TrackKind::Video && shows(clip, &self.clips))
            .map(|(_, clip)| clip)
            .collect();
        let from = bookends
            .iter()
            .find(|clip| clip.start == TimeCode::ZERO)
            .map_or(TimeCode::ZERO, |clip| clip.end());
        let until = bookends
            .iter()
            .find(|clip| clip.end() == end && clip.start >= from)
            .map_or(end, |clip| clip.start);
        (until > from).then_some((from, until))
    }

    pub(crate) fn first_free_moment(&self, timeline: &Timeline) -> Option<TimeCode> {
        if self.body(timeline).is_some() {
            return None;
        }
        let intro = timeline
            .clips()
            .find(|(_, clip)| clip.start == TimeCode::ZERO);
        intro.map(|(_, clip)| clip.end())
    }
}

pub(crate) fn placement(kit: &BrandKit, picture: (u32, u32), canvas: &Canvas) -> Transform {
    let size = (canvas.width, canvas.height);
    overlay(picture, size, kit.logo_size, kit.corner)
}

fn logo_clip(
    kit: &BrandKit,
    logo: &Asset,
    canvas: &Canvas,
    (from, to): (TimeCode, TimeCode),
) -> Clip {
    let content = Content::Asset {
        asset_id: logo.id,
        source_start: TimeCode::ZERO,
        speed: Speed::NORMAL,
    };
    let mut clip = Clip::new(ClipId::generate(), from, to - from, content);
    clip.transform = placement(kit, crate::manual::upright(logo), canvas);
    clip
}

fn add_logo(clip: Clip) -> Vec<EditCommand> {
    let id = TrackId::generate();
    vec![
        add_track(id, TrackKind::Video, LOGO_TRACK),
        EditCommand::AddClips {
            clips: vec![(id, clip)],
            placement: Placement::Strict,
        },
    ]
}

pub(crate) fn text_template(
    timeline: &Timeline,
    style: TextStyle,
    captions: &StyleId,
) -> Vec<EditCommand> {
    let tracks = timeline
        .tracks()
        .iter()
        .filter(|track| track.kind == TrackKind::Caption && !track.state.locked)
        .map(|track| EditCommand::SetCaptionStyle {
            track: track.id,
            style: captions.clone(),
        });
    std::iter::once(EditCommand::SetTextStyle { style })
        .chain(tracks)
        .collect()
}

pub(crate) fn cleared(timeline: &Timeline, owned: &Owned) -> Vec<EditCommand> {
    let pieces = |assets: &[Asset]| -> Vec<ClipId> {
        timeline
            .clips()
            .filter(|(_, clip)| shows(clip, assets))
            .map(|(_, clip)| clip.id)
            .collect()
    };
    let mut commands = Vec::new();
    for (clips, ripple) in [(pieces(&owned.logos), false), (pieces(&owned.clips), true)] {
        if !clips.is_empty() {
            commands.push(EditCommand::RemoveClips { clips, ripple });
        }
    }
    let emptied = timeline.tracks().iter().filter(|track| {
        let only_logos = track.clips.iter().all(|clip| shows(clip, &owned.logos));
        is_logo_track(track) && only_logos && !track.state.locked
    });
    commands.extend(emptied.map(|track| EditCommand::RemoveTrack { id: track.id }));
    commands
}

pub(crate) fn removed(timeline: &Timeline, owned: &Owned, kit: &BrandKit) -> Vec<EditCommand> {
    let mut commands = cleared(timeline, owned);
    let first = kit.templates.first();
    if first.is_some_and(|template| template.style == *timeline.text_style()) {
        commands.extend(text_template(
            timeline,
            TextStyle::default(),
            &StyleId::new("block"),
        ));
    }
    commands.push(EditCommand::SetBranded { branded: false });
    commands
}

fn whole(asset: &Asset, timeline: &Timeline) -> TimeCode {
    let rate = timeline.canvas().frame_rate;
    let length = asset.info.duration.unwrap_or_default();
    let snapped = rate.snap(length);
    if snapped > length {
        snapped - rate.frame_duration()
    } else {
        snapped
    }
}

pub(crate) struct Branding<'a> {
    pub(crate) kit: &'a BrandKit,
    pub(crate) media: &'a Media,
    pub(crate) owned: &'a Owned,
}

impl Branding<'_> {
    pub(crate) fn applied(
        &self,
        timeline: &Timeline,
        with_texts: bool,
        catalog: &AssetCatalog,
    ) -> Result<Vec<EditCommand>> {
        let mut draft = timeline.clone();
        let mut done = Vec::new();
        let mut step = |draft: &mut Timeline, commands: Vec<EditCommand>| {
            *draft =
                domain::apply(draft, &commands, catalog).map_err(|error| mapping::edit(&error))?;
            done.extend(commands);
            Ok(())
        };
        let mut first = cleared(&draft, self.owned);
        first.push(EditCommand::SetBranded { branded: true });
        if let Some(template) = self.kit.templates.first().filter(|_| with_texts) {
            first.extend(text_template(
                &draft,
                template.style.clone(),
                &template.captions,
            ));
        }
        step(&mut draft, first)?;
        let mut from = TimeCode::ZERO;
        if let Some(intro) = &self.media.intro {
            let length = whole(intro, &draft);
            let range = (TimeCode::ZERO, length);
            let commands = place_asset(
                &draft,
                intro,
                range,
                None,
                TimeCode::ZERO,
                Placement::Insert,
            );
            step(&mut draft, commands)?;
            from = length;
        }
        let until = draft.duration();
        if let Some(outro) = &self.media.outro {
            let range = (TimeCode::ZERO, whole(outro, &draft));
            let commands = place_asset(&draft, outro, range, None, until, Placement::Strict);
            step(&mut draft, commands)?;
        }
        if let Some(logo) = self.media.logo.as_ref().filter(|_| until > from) {
            let clip = logo_clip(self.kit, logo, draft.canvas(), (from, until));
            step(&mut draft, add_logo(clip))?;
        }
        Ok(done)
    }
}

fn captioned(before: &Timeline, after: &Timeline, kit: &BrandKit) -> Vec<EditCommand> {
    let has_captions = |timeline: &Timeline| {
        let mut clips = timeline.clips();
        clips.any(|(track, _)| track.kind == TrackKind::Caption)
    };
    let template = kit.templates.first().filter(|template| {
        after.is_branded()
            && template.style == *after.text_style()
            && !has_captions(before)
            && has_captions(after)
    });
    template.map_or_else(Vec::new, |template| {
        text_template(after, template.style.clone(), &template.captions)
    })
}

pub(crate) fn completed(
    before: &Timeline,
    after: &Timeline,
    owned: &Owned,
    kit: &BrandKit,
) -> Vec<EditCommand> {
    let mut commands = followed(before, after, owned, kit);
    commands.extend(captioned(before, after, kit));
    commands
}

fn followed(
    before: &Timeline,
    after: &Timeline,
    owned: &Owned,
    kit: &BrandKit,
) -> Vec<EditCommand> {
    let (old, Some(now)) = (owned.body(before), owned.body(after)) else {
        return Vec::new();
    };
    if !after.is_branded() || old == Some(now) {
        return Vec::new();
    }
    let known: Vec<_> = owned.logos_of(before).collect();
    let pieces: Vec<_> = owned.logos_of(after).collect();
    match (old, &known[..]) {
        (None, []) if pieces.is_empty() => {
            let chosen = kit.logos.first().and_then(|logo| {
                let mut logos = owned.logos.iter();
                logos.find(|asset| asset.path.ends_with(&logo.file))
            });
            chosen.map_or_else(Vec::new, |logo| {
                add_logo(logo_clip(kit, logo, after.canvas(), now))
            })
        }
        (Some(old), [(track, logo)])
            if (logo.start, logo.end()) == old
                && !pieces.is_empty()
                && pieces
                    .iter()
                    .any(|(_, clip)| (clip.start, clip.end()) != now) =>
        {
            let clip = Clip {
                start: now.0,
                duration: now.1 - now.0,
                ..Clip::clone(logo)
            };
            vec![
                EditCommand::RemoveClips {
                    clips: pieces.iter().map(|(_, clip)| clip.id).collect(),
                    ripple: false,
                },
                EditCommand::AddClips {
                    clips: vec![(track.id, clip)],
                    placement: Placement::Strict,
                },
            ]
        }
        _ => Vec::new(),
    }
}

pub(crate) fn length(media: &Media, timeline: &Timeline) -> TimeCode {
    let clips = [&media.intro, &media.outro].into_iter().flatten();
    clips.fold(TimeCode::ZERO, |total, clip| total + whole(clip, timeline))
}
