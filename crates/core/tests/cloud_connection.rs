use actualised_core::state::CompanyState;

#[tokio::test]
async fn persists_and_reloads_company_snapshot_without_external_db() {
    let temp_dir = std::env::temp_dir().join(format!(
        "actualised-snapshot-integration-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let dir_str = temp_dir.to_string_lossy().to_string();

    let mut state = CompanyState::init(&dir_str, None, Some("team_demo".to_string()))
        .await
        .expect("snapshot state should initialize");
    state
        .set_company_name("Demo Team".to_string())
        .await
        .expect("company name should persist");

    let reloaded = CompanyState::init(&dir_str, None, Some("team_demo".to_string()))
        .await
        .expect("snapshot should reload");
    assert_eq!(reloaded.company_name.as_deref(), Some("Demo Team"));

    let _ = std::fs::remove_dir_all(&temp_dir);
}
