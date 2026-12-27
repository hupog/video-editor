use crate::{CliError, Services, finish};
use clap::{Args, ValueEnum};
use contracts::{
    CreditDto, LicenseTermsDto, ServiceError, WebKindDto, WebPageDto, WebQueryDto, WebSourceDto,
};
use std::io::Write;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Kind {
    Image,
    Video,
    Audio,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Source {
    Commons,
    Openverse,
}

#[derive(Clone, Debug, Args)]
pub struct Search {
    pub kind: Kind,
    pub text: String,
    #[arg(long, value_enum, default_value_t = Source::Commons)]
    pub source: Source,
    #[arg(long, default_value_t = 1)]
    pub page: u32,
}

impl From<Search> for WebQueryDto {
    fn from(search: Search) -> Self {
        Self {
            text: search.text,
            kind: match search.kind {
                Kind::Image => WebKindDto::Image,
                Kind::Video => WebKindDto::Video,
                Kind::Audio => WebKindDto::Audio,
            },
            source: match search.source {
                Source::Commons => WebSourceDto::Commons,
                Source::Openverse => WebSourceDto::Openverse,
            },
            page: search.page,
        }
    }
}

const fn duty(terms: LicenseTermsDto) -> &'static str {
    match terms {
        LicenseTermsDto::Free => "libre",
        LicenseTermsDto::Attribution => "hay que citar",
        LicenseTermsDto::ShareAlike => "hay que citar y usar la misma licencia",
    }
}

fn list(page: &WebPageDto, out: &mut (dyn Write + Send)) -> Result<(), CliError> {
    for (item, number) in page.items.iter().zip(1..) {
        let duty = duty(item.credit.terms);
        writeln!(out, "{number:>3}  {}  [{duty}]", item.credit.line())?;
    }
    Ok(())
}

pub(crate) async fn search<S: Services>(
    services: &S,
    search: Search,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    list(&services.search_web(search.into()).await?, out)
}

pub(crate) async fn add<S: Services>(
    services: &S,
    project: Uuid,
    number: usize,
    search: Search,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let page = services.search_web(search.into()).await?;
    let chosen = number
        .checked_sub(1)
        .and_then(|index| page.items.into_iter().nth(index))
        .ok_or_else(|| ServiceError::NotFound {
            entity: format!("resultado {number}"),
        })?;
    writeln!(out, "{}", chosen.credit.line())?;
    let job = services.add_from_web(project, chosen).await?;
    finish(services, job, "Descarga", out).await?;
    Ok(())
}

pub(crate) async fn credits<S: Services>(
    services: &S,
    project: Uuid,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let credits = services.credits(project).await?;
    for line in credits.iter().map(CreditDto::line) {
        writeln!(out, "{line}")?;
    }
    Ok(())
}

pub(crate) async fn remind<S: Services>(
    services: &S,
    project: Uuid,
    out: &mut (dyn Write + Send),
) -> Result<(), CliError> {
    let owed = services.credits(project).await?;
    if owed.iter().any(CreditDto::needs_attribution) {
        writeln!(out, "Al publicarlo tienes que poner estos créditos:")?;
        credits(services, project, out).await?;
    }
    Ok(())
}
