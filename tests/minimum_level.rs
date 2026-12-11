//! The minimum level of a build that is the global default, with no layers of the app's own.
//!
//! This test sets the process's global subscriber, and reads the level `tracing` keeps for the whole process, so it runs in a
//! process of its own.

use axum_insights::AppInsights;
use tracing::Level;
use tracing_subscriber::filter::LevelFilter;

const CONNECTION_STRING: &str = "InstrumentationKey=00000000-0000-0000-0000-000000000000;IngestionEndpoint=https://ingest.example.com/;LiveEndpoint=https://live.example.com/";

#[tokio::test]
async fn without_layers_of_the_apps_own_nothing_below_the_minimum_level_is_switched_on() {
    let telemetry = AppInsights::default()
        .with_connection_string(CONNECTION_STRING.to_owned())
        .with_service_config("namespace", "name", "servername")
        .with_logs(true)
        .with_minimum_level(LevelFilter::INFO)
        .build_and_set_global_default()
        .unwrap();

    // The minimum level filters only this crate's own layers, but when no other layer wants what is below it, `tracing` still
    // switches that off for the whole process, so a DEBUG span or event costs as little as it did when the level was global.
    assert_eq!(LevelFilter::current(), LevelFilter::INFO);
    assert!(!tracing::enabled!(Level::DEBUG));
    assert!(tracing::enabled!(Level::INFO));

    telemetry.shutdown().await.unwrap();
}
