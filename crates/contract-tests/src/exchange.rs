use crate::FakeServices;
use async_trait::async_trait;
use contracts::{
    ExchangeKindDto, ExchangeReportDto, ExchangeService, ImportEditDto, LossDto, LossKindDto,
    MediaReferenceDto, Result,
};
use uuid::Uuid;

fn report(path: &str, found: bool) -> ExchangeReportDto {
    ExchangeReportDto {
        name: "Escena 4".into(),
        path: path.into(),
        clips: 3,
        media: vec![MediaReferenceDto {
            name: "toma.mov".into(),
            found,
        }],
        losses: vec![LossDto {
            kind: LossKindDto::Transitions,
            count: 2,
        }],
    }
}

#[async_trait]
impl ExchangeService for FakeServices {
    async fn export_edit(
        &self,
        _: Uuid,
        _: ExchangeKindDto,
        output: String,
        _: bool,
    ) -> Result<ExchangeReportDto> {
        Ok(report(&output, true))
    }

    async fn check_edit(&self, _: Uuid, edit: ImportEditDto) -> Result<ExchangeReportDto> {
        Ok(report(&edit.path, !edit.folders.is_empty()))
    }

    async fn import_edit(&self, _: Uuid, edit: ImportEditDto) -> Result<ExchangeReportDto> {
        let done = report(&edit.path, !edit.folders.is_empty());
        self.studio.edits.lock().unwrap().push(edit);
        Ok(done)
    }
}
