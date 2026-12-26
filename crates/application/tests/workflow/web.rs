use super::{Script, finish, setup};
use async_trait::async_trait;
use contracts::{
    CreditDto, ExchangeKindDto, ExchangeService, ImportEditDto, JobState, LicenseTermsDto,
    MediaLibraryService, PlaceMode, ProjectService, ServiceError, TICKS_PER_SECOND,
    TimelineCommandDto, TimelineService, WebItemDto, WebKindDto, WebMediaService, WebQueryDto,
    WebSourceDto,
};
use domain::{Credit, LicenseTerms, MediaKind, WebError, WebItem, WebLibrary, WebPage, WebQuery};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub(super) struct FakeLibrary;

#[async_trait]
impl WebLibrary for FakeLibrary {
    async fn search(&self, query: &WebQuery) -> Result<WebPage, WebError> {
        if query.text == "sin red" {
            return Err(WebError::Offline);
        }
        Ok(WebPage {
            items: vec![WebItem {
                credit: Credit {
                    title: query.text.clone(),
                    author: "Ana".into(),
                    license: "CC BY 4.0".into(),
                    license_url: "https://creativecommons.org/licenses/by/4.0".into(),
                    origin_url: "https://example.org/olas".into(),
                    terms: LicenseTerms::Attribution,
                },
                kind: MediaKind::Video,
                file_url: "https://example.org/olas.webm".into(),
                preview_url: None,
                width: 1920,
                height: 1080,
                duration: None,
                bytes: None,
            }],
            more: false,
        })
    }

    async fn picture(&self, _: &str) -> Result<Vec<u8>, WebError> {
        Err(WebError::Busy)
    }

    async fn download(
        &self,
        item: &WebItem,
        folder: &Path,
        progress: &(dyn Fn(f32) + Send + Sync),
    ) -> Result<PathBuf, WebError> {
        if item.credit.title == "endless" {
            std::future::pending::<()>().await;
        }
        std::fs::create_dir_all(folder)?;
        let path = folder.join(format!("{}.webm", item.credit.title));
        std::fs::write(&path, item.credit.title.as_bytes())?;
        progress(1.0);
        Ok(path)
    }
}

pub(super) async fn found(
    core: &application::Core,
    text: &str,
) -> Result<WebItemDto, ServiceError> {
    let query = WebQueryDto {
        text: text.into(),
        kind: WebKindDto::Video,
        source: WebSourceDto::Commons,
        page: 1,
    };
    let page = core.search_web(query).await?;
    Ok(page.items[0].clone())
}

async fn credited(core: &application::Core, project: Uuid) -> Vec<String> {
    let credits = core.credits(project).await.unwrap();
    credits.iter().map(CreditDto::line).collect()
}

#[tokio::test]
async fn a_web_file_is_imported_with_its_credit_and_named_only_when_used() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let item = found(&setup.core, " olas ").await.unwrap();
    let job = setup.core.add_from_web(setup.project, item).await.unwrap();
    let state = finish(&setup.core, job).await;
    assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
    let assets = setup.core.assets(setup.project).await.unwrap();
    let own = assets
        .iter()
        .find(|asset| asset.path.ends_with("talk.mp4"))
        .unwrap();
    assert_eq!(own.credit, None);
    let added = assets
        .iter()
        .find(|asset| asset.path.ends_with("olas.webm"))
        .unwrap();
    let folder = setup.folder.path().join("web-media");
    assert!(Path::new(&added.path).starts_with(folder));
    let credit = added.credit.as_ref().unwrap();
    assert_eq!(credit.terms, LicenseTermsDto::Attribution);
    let unused = credited(&setup.core, setup.project).await;
    assert_eq!(unused, Vec::<String>::new());

    let revision = setup.core.snapshot(setup.project).await.unwrap().revision;
    let place = |at_ticks| TimelineCommandDto::PlaceAsset {
        asset: added.id,
        source_start_ticks: 0,
        duration_ticks: TICKS_PER_SECOND,
        track: None,
        at_ticks,
        mode: PlaceMode::Insert,
    };
    let twice = vec![place(0), place(TICKS_PER_SECOND)];
    setup
        .core
        .apply(setup.project, revision, twice)
        .await
        .unwrap();
    assert_eq!(
        credited(&setup.core, setup.project).await,
        [
            "«olas» · Ana · CC BY 4.0 · https://creativecommons.org/licenses/by/4.0 · https://example.org/olas"
        ]
    );
}

#[tokio::test]
async fn a_web_file_found_again_after_bringing_an_edit_keeps_its_credit() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let item = found(&setup.core, "olas").await.unwrap();
    let job = setup.core.add_from_web(setup.project, item).await.unwrap();
    finish(&setup.core, job).await;
    let assets = setup.core.assets(setup.project).await.unwrap();
    let added = assets.iter().find(|asset| asset.credit.is_some()).unwrap();
    let revision = setup.core.snapshot(setup.project).await.unwrap().revision;
    let place = TimelineCommandDto::PlaceAsset {
        asset: added.id,
        source_start_ticks: 0,
        duration_ticks: TICKS_PER_SECOND,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Insert,
    };
    let placed = setup.core.apply(setup.project, revision, vec![place]);
    placed.await.unwrap();
    let output = setup.folder.path().join("corte.fcpxml");
    let output = output.display().to_string();
    let kind = ExchangeKindDto::Fcpxml;
    let sent = setup.core.export_edit(setup.project, kind, output, false);
    let edit = ImportEditDto {
        path: sent.await.unwrap().path,
        folders: Vec::new(),
        frame_rate: None,
    };
    let other = setup.core.create("Otro".into()).await.unwrap().id;
    setup.core.import_edit(other, edit).await.unwrap();
    assert_eq!(credited(&setup.core, other).await, Vec::<String>::new());
    let again = setup.core.import(other, vec![added.path.clone()]);
    finish(&setup.core, again.await.unwrap()).await;
    assert_eq!(setup.core.assets(other).await.unwrap().len(), 1);
    assert_eq!(credited(&setup.core, other).await.len(), 1);
}

#[tokio::test]
async fn failed_and_cancelled_downloads_add_nothing() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let before = setup.core.assets(setup.project).await.unwrap();
    let broken = found(&setup.core, "broken").await.unwrap();
    let job = setup
        .core
        .add_from_web(setup.project, broken)
        .await
        .unwrap();
    assert!(matches!(
        finish(&setup.core, job).await,
        JobState::Failed {
            error: ServiceError::Invalid { .. }
        }
    ));
    let folder = setup.folder.path().join("web-media");
    let left = folder.join(setup.project.to_string()).join("broken.webm");
    assert!(!left.exists());

    let endless = found(&setup.core, "endless").await.unwrap();
    let job = setup
        .core
        .add_from_web(setup.project, endless)
        .await
        .unwrap();
    contracts::JobService::cancel(&setup.core, job)
        .await
        .unwrap();
    assert_eq!(finish(&setup.core, job).await, JobState::Cancelled);
    assert_eq!(setup.core.assets(setup.project).await.unwrap(), before);
}

#[tokio::test]
async fn an_empty_search_and_a_missing_connection_are_told_apart() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let empty = found(&setup.core, "  ").await;
    assert!(matches!(empty, Err(ServiceError::Invalid { .. })));
    let offline = found(&setup.core, "sin red").await;
    assert!(matches!(offline, Err(ServiceError::Unavailable { service, .. }) if service == "web"));
}
