use contract_tests::FakeServices;

#[tokio::test]
async fn the_fake_follows_the_shared_contract() {
    let fake = FakeServices::default();
    contract_tests::check(&fake, fake.project, fake.job).await;
}
