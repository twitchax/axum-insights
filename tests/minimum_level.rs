//! The minimum level of a build that is the global default, with logs on and no layers of the app's own.

mod support;

#[tokio::test]
async fn with_logs_and_without_layers_of_the_apps_own_nothing_below_the_minimum_level_is_switched_on() {
    support::assert_nothing_below_the_minimum_level_is_switched_on(true).await;
}
