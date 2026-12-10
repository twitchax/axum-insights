//! A build that cannot become the global default.
//!
//! These tests set the process's global subscriber, so they run in a process of their own.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use axum_insights::AppInsights;
use opentelemetry::{
    metrics::{noop::NoopMeterProvider, Meter, MeterProvider},
    trace::{noop::NoopTracer, TracerProvider},
    InstrumentationScope,
};

const CONNECTION_STRING: &str = "InstrumentationKey=00000000-0000-0000-0000-000000000000;IngestionEndpoint=https://ingest.example.com/;LiveEndpoint=https://live.example.com/";

/// A tracer provider that keeps the name of every tracer asked of it.
#[derive(Clone, Debug, Default)]
struct RecordingTracerProvider {
    names: Arc<Mutex<Vec<String>>>,
}

impl TracerProvider for RecordingTracerProvider {
    type Tracer = NoopTracer;

    fn tracer_with_scope(&self, scope: InstrumentationScope) -> NoopTracer {
        self.names.lock().unwrap().push(scope.name().to_owned());

        NoopTracer::new()
    }
}

/// A meter provider that keeps the name of every meter asked of it.
#[derive(Clone, Debug, Default)]
struct RecordingMeterProvider {
    names: Arc<Mutex<Vec<String>>>,
}

impl MeterProvider for RecordingMeterProvider {
    fn meter_with_scope(&self, scope: InstrumentationScope) -> Meter {
        self.names.lock().unwrap().push(scope.name().to_owned());

        NoopMeterProvider::new().meter_with_scope(scope)
    }
}

#[test]
fn a_build_after_another_global_subscriber_fails_at_once_and_changes_nothing_global() {
    let tracer_provider = RecordingTracerProvider::default();
    let meter_provider = RecordingMeterProvider::default();

    opentelemetry::global::set_tracer_provider(tracer_provider.clone());
    opentelemetry::global::set_meter_provider(meter_provider.clone());
    tracing::subscriber::set_global_default(tracing_subscriber::registry()).unwrap();

    // Build on a current-thread runtime, where a drop that waits on the runtime never returns.  The build runs on a thread of
    // its own, so that a build that blocks fails the test instead of hanging it.
    let (sender, receiver) = std::sync::mpsc::channel();

    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();

        let result = runtime.block_on(async {
            AppInsights::default()
                .with_connection_string(CONNECTION_STRING.to_owned())
                .with_service_config("namespace", "name", "servername")
                .with_live_metrics(true)
                .with_logs(true)
                .with_metrics(true)
                .with_catch_panic(true)
                .build_and_set_global_default()
                .map(|_| ())
                .map_err(|error| error.to_string())
        });

        let _ = sender.send(result);
    });

    let result = receiver.recv_timeout(Duration::from_secs(10)).expect("the build blocked");
    assert_eq!(result, Err("a global default trace dispatcher has already been set".to_owned()));

    // The app's own providers are still the global ones.
    let _tracer = opentelemetry::global::tracer("after the failed build");
    let _meter = opentelemetry::global::meter("after the failed build");

    assert_eq!(*tracer_provider.names.lock().unwrap(), ["after the failed build"]);
    assert_eq!(*meter_provider.names.lock().unwrap(), ["after the failed build"]);
}
