use crate::{CliError, Services, finish};
use clap::{Subcommand, ValueEnum};
use contracts::{
    AiRequestDto, JobOutcome, LanguageDto, PlatformDto, PostDto, RatingDto, ServiceError, letters,
};
use std::io::Write;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Platform {
    #[value(name = "tiktok")]
    TikTok,
    Reels,
    Shorts,
    #[value(name = "linkedin")]
    LinkedIn,
    #[value(name = "youtube")]
    YouTube,
}

impl From<Platform> for PlatformDto {
    fn from(platform: Platform) -> Self {
        match platform {
            Platform::TikTok => Self::TikTok,
            Platform::Reels => Self::InstagramReels,
            Platform::Shorts => Self::YouTubeShorts,
            Platform::LinkedIn => Self::LinkedIn,
            Platform::YouTube => Self::YouTube,
        }
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum PostLanguage {
    Es,
    En,
}

impl From<PostLanguage> for LanguageDto {
    fn from(language: PostLanguage) -> Self {
        match language {
            PostLanguage::Es => Self::Spanish,
            PostLanguage::En => Self::English,
        }
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Opinion {
    Like,
    Dislike,
    None,
}

#[derive(Debug, Subcommand)]
pub enum PostAction {
    #[command(about = "Escribe con IA el título, la descripción y los hashtags")]
    Write {
        project: Uuid,
        platform: Platform,
        #[arg(long, value_enum, default_value_t = PostLanguage::Es)]
        language: PostLanguage,
    },
    #[command(about = "Muestra lo que se enviaría a la IA para escribir ese texto")]
    Preview {
        project: Uuid,
        platform: Platform,
        #[arg(long, value_enum, default_value_t = PostLanguage::Es)]
        language: PostLanguage,
    },
    #[command(about = "Muestra los textos guardados, con los créditos obligatorios")]
    Show { project: Uuid },
}

pub(crate) async fn run<S: Services>(
    services: &S,
    action: PostAction,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    match action {
        PostAction::Write {
            project,
            platform,
            language,
        } => {
            let job = services
                .write_post(project, platform.into(), language.into())
                .await?;
            if let JobOutcome::PostWritten { post } = finish(services, job, "Texto", out).await? {
                show(services, project, &post, out).await?;
            }
        }
        PostAction::Preview {
            project,
            platform,
            language,
        } => {
            let request = AiRequestDto::Post {
                platform: platform.into(),
                language: language.into(),
            };
            let sent = services.preview_outbound(project, request).await?;
            writeln!(out, "{sent}")?;
        }
        PostAction::Show { project } => {
            for post in services.posts(project).await? {
                show(services, project, &post, out).await?;
            }
        }
    }
    Ok(())
}

async fn show<S: Services>(
    services: &S,
    project: Uuid,
    post: &PostDto,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let preset = post.platform.preset();
    writeln!(out, "\n== {} ==", preset.name)?;
    if preset.title_letters.is_some() {
        writeln!(out, "Título: {}\n", post.title)?;
    }
    let text = post.text(&services.credits(project).await?);
    writeln!(out, "{text}")?;
    let length = letters(&text);
    if length > preset.text_letters {
        writeln!(
            out,
            "Aviso: tiene {length} caracteres y {} admite {}.",
            preset.name, preset.text_letters
        )?;
    }
    Ok(())
}

pub(crate) async fn warn_about_length<S: Services>(
    services: &S,
    project: Uuid,
    platform: Option<PlatformDto>,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let duration = services.snapshot(project).await?.duration_ticks;
    let notice =
        platform.and_then(|platform| platform.length_notice(duration, LanguageDto::Spanish));
    if let Some(notice) = notice {
        writeln!(out, "Aviso: {notice} Se exporta igualmente.")?;
    }
    Ok(())
}

pub(crate) async fn rate<S: Services>(
    services: &S,
    project: Uuid,
    opinion: Opinion,
) -> Result<(), CliError> {
    let rating = match opinion {
        Opinion::Like => Some(RatingDto::Liked),
        Opinion::Dislike => Some(RatingDto::Disliked),
        Opinion::None => None,
    };
    services
        .rate_example(project, rating)
        .await
        .map_err(|error| match error {
            ServiceError::NotFound { .. } => ServiceError::NotFound {
                entity: "un vídeo exportado de ese proyecto".into(),
            },
            other => other,
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cli, run as run_command};
    use clap::Parser;
    use contract_tests::FakeServices;

    async fn typed(services: &FakeServices, words: &str) -> Result<String, CliError> {
        let command = Cli::try_parse_from(words.split(' ')).unwrap().command;
        let mut out = Vec::new();
        run_command(services, command, &mut out).await?;
        Ok(String::from_utf8(out).unwrap())
    }

    #[tokio::test]
    async fn a_video_is_exported_for_a_platform_rated_and_described() {
        let services = FakeServices::default();
        let project = services.project;
        assert!(
            typed(&services, &format!("ve rate {project} like"))
                .await
                .is_err()
        );
        typed(
            &services,
            &format!("ve export {project} out.mp4 --platform reels"),
        )
        .await
        .unwrap();
        let exported = services.studio.exports.lock().unwrap()[0].platform;
        assert_eq!(exported, Some(PlatformDto::InstagramReels));
        typed(&services, &format!("ve rate {project} dislike"))
            .await
            .unwrap();
        let rating = services.studio.examples.lock().unwrap()[0].rating;
        assert_eq!(rating, Some(RatingDto::Disliked));
        let shown = typed(&services, &format!("ve post write {project} youtube"))
            .await
            .unwrap();
        assert!(shown.contains("Título: Cierra antes") && shown.contains("#finanzas"));
    }
}
