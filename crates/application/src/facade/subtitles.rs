use super::{Core, Shared, blocking, view};
use crate::jobs::JobHandle;
use crate::mapping::{self, invalid};
use crate::subtitles::{self, Cue, LARGEST_FILE};
use async_trait::async_trait;
use contracts::{
    ExportDto, ImportedSubtitlesDto, Result, SubtitleFormatDto, SubtitleOutputDto, SubtitleService,
};
use domain::{
    AssetCatalog, Container, EditCommand, ExportRequest, Origin, ProjectId, Timeline, TrackKind,
    TrackState,
};
use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

fn content(path: &Path) -> Result<Vec<u8>> {
    let unreadable = |_| invalid("the subtitle file cannot be read");
    let is_file = std::fs::metadata(path).map_err(unreadable)?.is_file();
    if !is_file {
        return Err(invalid("the subtitle file cannot be read"));
    }
    let file = File::open(path).map_err(unreadable)?;
    let mut data = Vec::new();
    let mut limited = file.take(LARGEST_FILE + 1);
    let size = limited.read_to_end(&mut data).map_err(unreadable)?;
    if u64::try_from(size).unwrap_or(u64::MAX) > LARGEST_FILE {
        return Err(invalid("the subtitle file is larger than 5 MB"));
    }
    Ok(data)
}

fn without_captions(timeline: &Timeline) -> Vec<EditCommand> {
    let hidden = |timeline: &Timeline| -> Vec<EditCommand> {
        let tracks = timeline.tracks().iter();
        tracks
            .filter(|track| track.kind == TrackKind::Caption)
            .map(|track| EditCommand::SetTrackState {
                id: track.id,
                state: TrackState {
                    hidden: true,
                    ..track.state
                },
            })
            .collect()
    };
    let nested = timeline.sequences().iter().flat_map(|sequence| {
        let inner = timeline.opened(sequence.id());
        let commands = inner.map_or_else(Vec::new, |inner| hidden(&inner));
        EditCommand::inside(Some(sequence.id()), commands)
    });
    hidden(timeline).into_iter().chain(nested).collect()
}

fn save(asked: &Path, cues: &[Cue], format: SubtitleFormatDto, replaces: bool) -> Result<PathBuf> {
    let text = subtitles::written(cues, format);
    let failed = |_| invalid("the subtitle file cannot be written");
    if replaces {
        std::fs::write(asked, text).map_err(failed)?;
        return Ok(asked.to_owned());
    }
    let extension = asked.extension().unwrap_or_default().to_string_lossy();
    let stem = asked.file_stem().unwrap_or_default().to_string_lossy();
    let mut path = asked.to_owned();
    let mut copy = 2;
    let mut file = loop {
        match File::create_new(&path) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                path.set_file_name(format!("{stem} ({copy}).{extension}"));
                copy += 1;
            }
            created => break created.map_err(failed)?,
        }
    };
    file.write_all(text.as_bytes()).map_err(failed)?;
    Ok(path)
}

impl Shared {
    pub(super) fn deliver(
        &self,
        request: &ExportRequest,
        options: &ExportDto,
        job: &JobHandle,
        report: &dyn Fn(f32),
    ) -> Result<Option<PathBuf>> {
        let output = match request.encoding.container {
            Container::Image => SubtitleOutputDto::InVideo,
            _ => options.subtitles,
        };
        let cues = subtitles::cues(&request.timeline);
        let cues = match request.range {
            Some(range) => subtitles::within(cues, range),
            None => cues,
        };
        let has_captions = !cues.is_empty();
        let apart = if output.is_in_video() || !has_captions {
            None
        } else {
            let commands = without_captions(&request.timeline);
            let assets: AssetCatalog = request
                .assets
                .iter()
                .map(|(id, asset)| (*id, asset.facts()))
                .collect();
            let plain = domain::apply(&request.timeline, &commands, &assets)
                .map_err(|error| mapping::edit(&error))?;
            Some(ExportRequest {
                timeline: Arc::new(plain),
                ..request.clone()
            })
        };
        self.ports
            .exporter
            .export(apart.as_ref().unwrap_or(request), &job.cancel, report)
            .map_err(|error| mapping::written(error, request))?;
        let Some(format) = output.file().filter(|_| has_captions) else {
            return Ok(None);
        };
        let path = request.output.with_extension(format.extension());
        let confirmed = options
            .replaceable_subtitles()
            .filter(|_| options.settings.replaces_subtitles)
            .and_then(|asked| std::path::absolute(asked).ok());
        let replaces = confirmed.is_some_and(|asked| asked == path);
        save(&path, &cues, format, replaces).map(Some)
    }

    fn import_subtitles(&self, id: ProjectId, path: &Path) -> Result<ImportedSubtitlesDto> {
        let mut found = subtitles::read(&content(path)?)?;
        let scope = self.scope(id);
        let (revision, commands) = self.with_history(id, |history| {
            let commands = subtitles::placed(&view(history, scope), &mut found)?;
            Ok((history.revision(), EditCommand::inside(scope, commands)))
        })?;
        Ok(ImportedSubtitlesDto {
            timeline: self.edit(id, revision, &commands, Origin::User)?,
            added: found.cues.len(),
            ignored: found.ignored,
        })
    }

    fn export_subtitles(&self, id: ProjectId, path: &Path, replaces: bool) -> Result<String> {
        let is = |format: SubtitleFormatDto| {
            path.extension()
                .is_some_and(|own| own.eq_ignore_ascii_case(format.extension()))
        };
        let format = SubtitleFormatDto::ALL
            .into_iter()
            .find(|format| is(*format))
            .ok_or_else(|| invalid("the file must end in .srt or .vtt"))?;
        let timeline = self.with_history(id, |history| Ok(Arc::clone(history.timeline())))?;
        let cues = subtitles::cues(&timeline);
        if cues.is_empty() {
            return Err(invalid("the video has no captions"));
        }
        save(path, &cues, format, replaces).map(|path| path.display().to_string())
    }
}

#[async_trait]
impl SubtitleService for Core {
    async fn import_subtitles(&self, project: Uuid, path: String) -> Result<ImportedSubtitlesDto> {
        let (shared, id) = (Arc::clone(&self.shared), ProjectId::from_uuid(project));
        blocking(move || shared.import_subtitles(id, Path::new(&path))).await
    }

    async fn export_subtitles(
        &self,
        project: Uuid,
        path: String,
        replaces: bool,
    ) -> Result<String> {
        let (shared, id) = (Arc::clone(&self.shared), ProjectId::from_uuid(project));
        blocking(move || shared.export_subtitles(id, Path::new(&path), replaces)).await
    }
}
