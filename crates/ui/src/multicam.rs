use crate::editor::Message;
use crate::focus::button;
use crate::style;
use crate::texts::Language;
use contracts::{AssetDto, ClipKind, TimelineCommandDto, TimelineDto};
use iced::widget::image::Handle;
use iced::widget::{Row, column, image, row, text};
use iced::{Center, Element, Fill};
use std::collections::HashMap;
use uuid::Uuid;

pub(crate) fn switch(timeline: &TimelineDto, at: i64, camera: usize) -> Option<TimelineCommandDto> {
    let angles = timeline.angles_at(at);
    let angle = angles.get(camera.checked_sub(1)?)?;
    angle.clip.map(|_| TimelineCommandDto::SwitchAngle {
        track: angle.track,
        at_ticks: at,
    })
}

pub(crate) fn panel<'a>(
    timeline: &TimelineDto,
    at: i64,
    names: &'a HashMap<Uuid, String>,
    thumbnails: &HashMap<(Uuid, i64), Handle>,
    language: Language,
) -> Option<Element<'a, Message>> {
    let angles = timeline.angles_at(at);
    if angles.is_empty() {
        return None;
    }
    let cameras = angles.iter().zip(1_usize..).map(|(angle, number)| {
        let asset = angle.clip.and_then(|clip| match clip.kind {
            ClipKind::Asset { asset_id, .. } => Some(asset_id),
            _ => None,
        });
        let name = asset.and_then(|asset| names.get(&asset));
        let picture = asset.and_then(|asset| thumbnails.get(&(asset, 0)));
        let label = row![
            text(number.to_string()).size(16),
            text(name.map_or("—", String::as_str)).size(11),
        ]
        .spacing(6)
        .align_y(Center);
        let content =
            picture.map_or_else(Row::new, |picture| row![image(picture.clone()).height(30)]);
        button(content.push(label).spacing(6).align_y(Center))
            .padding([3, 8])
            .style(style::toggle(angle.shown))
            .on_press_maybe(angle.clip.map(|_| Message::CameraChosen(number)))
            .into()
    });
    let help = language.pick(
        "Pulsa el número de la cámara que se ve desde aquí. Ctrl y arrastrar un corte lo mueve.",
        "Press the number of the camera to show from here. Ctrl-drag a cut to move it.",
    );
    let panel = column![
        Row::with_children(cameras)
            .spacing(6)
            .wrap()
            .vertical_spacing(6),
        text(help).size(11).style(style::muted),
    ];
    Some(panel.spacing(4).width(Fill).into())
}

pub(crate) fn chosen<'a>(count: usize, language: Language) -> Option<Element<'a, Message>> {
    if count == 0 {
        return None;
    }
    let help = language.pick(
        "Elige todas las grabaciones de la misma escena, también la de una grabadora de sonido.",
        "Choose every recording of the same scene, a sound recorder included.",
    );
    let create = button(text(language.pick("Crear multicámara", "Create multicam")).size(12))
        .padding([4, 10])
        .style(style::chosen)
        .on_press_maybe((count > 1).then_some(Message::CreateMulticam));
    let clear = button(text(language.pick("Quitar selección", "Clear selection")).size(12))
        .padding([4, 10])
        .style(style::quiet)
        .on_press(Message::RecordingsCleared);
    let bar = column![
        text(help).size(11).style(style::muted),
        row![create, clear].spacing(6).wrap().vertical_spacing(6),
    ];
    Some(bar.spacing(6).into())
}

pub(crate) fn choose<'a>(
    recordings: &[Uuid],
    assets: &[AssetDto],
    asset: &AssetDto,
    language: Language,
) -> Element<'a, Message> {
    let is_camera = |id: &&Uuid| assets.iter().any(|one| one.id == **id && one.has_video);
    let position = recordings.iter().position(|chosen| *chosen == asset.id);
    let label = match position {
        None => language.pick("Multicámara", "Multicam").into(),
        Some(index) if asset.has_video => {
            let number = recordings[..=index].iter().filter(is_camera).count();
            format!("{} {number}", language.pick("Cámara", "Camera"))
        }
        Some(_) => language.pick("Sonido", "Sound").into(),
    };
    button(text(label).size(11))
        .padding([3, 7])
        .style(style::toggle(position.is_some()))
        .on_press(Message::RecordingChosen(asset.id))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::{
        ClipDto, ColorDto, LookDto, TICKS_PER_SECOND, TextStyleDto, TrackDto, TrackType, VolumeDto,
    };
    use iced_test::simulator;

    fn camera(link: Uuid, seconds: i64, disabled: bool) -> TrackDto {
        let clip = ClipDto {
            id: Uuid::now_v7(),
            start_ticks: 0,
            duration_ticks: seconds * TICKS_PER_SECOND,
            kind: ClipKind::Asset {
                asset_id: Uuid::now_v7(),
                source_start_ticks: 0,
            },
            link_id: Some(link),
            disabled,
            speed_percent: 100.0,
            look: LookDto::default(),
            color: ColorDto::default(),
            volume: VolumeDto::default(),
            transition: None,
            lut: None,
            mask: None,
            keyframes: Vec::new(),
            effects: Vec::new(),
            blend: contracts::BlendDto::Normal,
            details: contracts::ClipDetailsDto::default(),
            color_steps: Vec::new(),
            camera: contracts::CameraLogDto::None,
            graphic: contracts::GraphicDto::default(),
        };
        TrackDto {
            id: Uuid::now_v7(),
            kind: TrackType::Video,
            name: "V".into(),
            locked: false,
            muted: false,
            solo: false,
            hidden: false,
            gain_db: 0.0,
            effects: contracts::SoundEffectsDto::default(),
            clips: vec![clip],
        }
    }

    fn timeline(tracks: Vec<TrackDto>) -> TimelineDto {
        TimelineDto {
            project_id: Uuid::now_v7(),
            revision: 1,
            width: 1080,
            height: 1920,
            frame_ticks: TICKS_PER_SECOND / 30,
            duration_ticks: 10 * TICKS_PER_SECOND,
            tracks,
            can_undo: false,
            can_redo: false,
            markers: Vec::new(),
            text_style: TextStyleDto::default(),
            is_branded: true,
            has_brand_clips: false,
            missing_font: None,
            nested: Vec::new(),
        }
    }

    #[test]
    fn a_number_or_a_click_chooses_the_camera_under_the_playhead() {
        let link = Uuid::now_v7();
        let cameras = timeline(vec![
            camera(link, 10, false),
            camera(link, 10, true),
            camera(link, 4, true),
        ]);
        let shown: Vec<_> = cameras.angles_at(0).iter().map(|one| one.shown).collect();
        assert_eq!(shown, [true, false, false]);
        assert_eq!(
            switch(&cameras, 7, 2),
            Some(TimelineCommandDto::SwitchAngle {
                track: cameras.tracks[1].id,
                at_ticks: 7,
            })
        );
        for missing in [0, 4, 9] {
            assert_eq!(switch(&cameras, 7, missing), None);
        }
        assert_eq!(switch(&cameras, 5 * TICKS_PER_SECOND, 3), None);

        let names = HashMap::new();
        let panel = panel(&cameras, 0, &names, &HashMap::new(), Language::Spanish);
        let mut screen = simulator(panel.unwrap());
        screen.click("2").unwrap();
        let sent: Vec<_> = screen.into_messages().collect();
        assert!(matches!(sent[..], [Message::CameraChosen(2)]), "{sent:?}");
    }

    #[test]
    fn ordinary_clips_have_no_cameras() {
        let alone = timeline(vec![
            camera(Uuid::now_v7(), 10, false),
            camera(Uuid::now_v7(), 10, false),
        ]);
        assert_eq!(switch(&alone, 0, 1), None);
        assert!(
            panel(
                &alone,
                0,
                &HashMap::new(),
                &HashMap::new(),
                Language::Spanish
            )
            .is_none()
        );
    }

    #[test]
    fn chosen_recordings_show_the_camera_number_they_will_have() {
        let asset = |has_video| AssetDto {
            id: Uuid::now_v7(),
            path: String::new(),
            duration_ticks: None,
            width: 0,
            height: 0,
            has_video,
            has_audio: true,
            analyzed: false,
            available: true,
            credit: None,
        };
        let assets = [asset(false), asset(true), asset(true)];
        let chosen = [assets[0].id, assets[2].id];
        for (asset, label) in assets.iter().zip(["Sonido", "Multicámara", "Cámara 1"]) {
            let mut screen = simulator(choose(&chosen, &assets, asset, Language::Spanish));
            screen.click(label).unwrap();
            let sent: Vec<_> = screen.into_messages().collect();
            assert!(matches!(sent[..], [Message::RecordingChosen(id)] if id == asset.id));
        }
    }

    #[test]
    fn a_multicam_needs_two_chosen_recordings() {
        let pressed = |count| {
            let mut screen = simulator(chosen(count, Language::Spanish).unwrap());
            screen.click("Crear multicámara").unwrap();
            screen.into_messages().count()
        };
        assert_eq!((pressed(1), pressed(2)), (0, 1));
        assert!(chosen(0, Language::Spanish).is_none());
    }
}
