//! The minimum level of a build that is the global default, with logs off and no layers of the app's own.
//!
//! With logs off, the logs layer is absent, and `tracing` combines the level hints another way, so this needs its own check.

mod support;

#[tokio::test]
async fn without_logs_or_layers_of_the_apps_own_nothing_below_the_minimum_level_is_switched_on() {
    support::assert_nothing_below_the_minimum_level_is_switched_on(false).await;
}
