use super::*;
use contract_tests::FakeServices;
use contracts::{ClipKind, TimelineDto};

#[tokio::test]
async fn unnesting_a_changed_clip_asks_for_a_confirmation() {
    let services = FakeServices::default();
    let project = services.project;
    let mut timeline = TimelineDto::clone(&*services.snapshot(project).await.unwrap());
    let holder = &mut timeline.tracks[0].clips[0];
    let clip = holder.id;
    holder.kind = ClipKind::Nested {
        sequence: Uuid::nil(),
        source_start_ticks: 0,
    };
    holder.speed_percent = 200.0;
    services.show(timeline);
    let typed = async |order: String| {
        let command = Cli::try_parse_from(order.split(' ')).unwrap().command;
        run(&services, command, &mut Vec::new()).await
    };
    let refused = typed(format!("ve unnest {project} {clip}")).await;
    let told = refused.unwrap_err().to_string();
    assert!(
        told.contains("velocidad") && told.contains("--drop-changes"),
        "{told}"
    );
    assert_eq!(
        services.snapshot(project).await.unwrap().tracks[0]
            .clips
            .len(),
        1
    );
    typed(format!("ve unnest {project} {clip} --drop-changes"))
        .await
        .unwrap();
    assert!(
        services.snapshot(project).await.unwrap().tracks[0]
            .clips
            .is_empty()
    );
}
