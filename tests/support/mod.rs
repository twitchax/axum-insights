//! What the minimum-level integration tests share.  Each test sets the process's global subscriber and reads the level
//! `tracing` keeps for the whole process, so each runs in a test binary of its own.

use axum_insights::AppInsights;
use tracing::Level;
use tracing_subscriber::filter::LevelFilter;

const CONNECTION_STRING: &str = "InstrumentationKey=00000000-0000-0000-0000-000000000000;IngestionEndpoint=https://ingest.example.com/;LiveEndpoint=https://live.example.com/";

/// Builds the global default at an INFO minimum level, with no layers of the app's own, and asserts that nothing below INFO
/// is switched on for the process.
///
/// The minimum level filters events only for this crate's own layers, but when no other layer wants what is below it,
/// `tracing` still switches that off for the whole process, so a DEBUG span or event costs as little as it did when the
/// level was global.
pub async fn assert_nothing_below_the_minimum_level_is_switched_on(should_export_logs: bool) {
    let telemetry = AppInsights::default()
        .with_connection_string(CONNECTION_STRING.to_owned())
        .with_service_config("namespace", "name", "servername")
        .with_logs(should_export_logs)
        .with_minimum_level(LevelFilter::INFO)
        .build_and_set_global_default()
        .unwrap();

    assert_eq!(LevelFilter::current(), LevelFilter::INFO);
    assert!(!tracing::enabled!(Level::DEBUG));
    assert!(tracing::enabled!(Level::INFO));

    telemetry.shutdown().await.unwrap();
}
