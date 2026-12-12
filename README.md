[![Build and Test](https://github.com/twitchax/axum-insights/actions/workflows/build.yml/badge.svg)](https://github.com/twitchax/axum-insights/actions/workflows/build.yml)
[![codecov](https://codecov.io/gh/twitchax/axum-insights/branch/main/graph/badge.svg?token=35MZN0YFZF)](https://codecov.io/gh/twitchax/axum-insights)
[![Version](https://img.shields.io/crates/v/axum-insights.svg)](https://crates.io/crates/axum-insights)
[![Crates.io](https://img.shields.io/crates/d/axum-insights?label=crate)](https://crates.io/crates/axum-insights)
[![Documentation](https://docs.rs/axum-insights/badge.svg)](https://docs.rs/axum-insights)
[![Rust](https://img.shields.io/badge/rust-stable-blue.svg?maxAge=3600)](https://github.com/twitchax/axum-insights)
[![License:MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

# axum-insights

An [Azure Application Insights](https://docs.microsoft.com/en-us/azure/azure-monitor/app/app-insights-overview) 
exporter for [axum](https://github.com/tokio-rs/axum) via [`tracing`](https://github.com/tokio-rs/tracing).

## Usage

This library is meant to be used as a layer for axum.  It will automatically instrument your axum application, and send telemetry to Azure Application Insights.
As the ecosystem matures, more features will be added.

## Example

The following example is a "complete" example, which means that it includes all of the optional features of this library.

```rust
use serde::{Serialize, Deserialize};
use axum::Router;
use axum::http::HeaderName;
use axum_insights::AppInsights;
use axum_insights::AppInsightsError;
use axum_insights::PanicMessage;
use axum_insights::url_mapper;
use tracing_subscriber::filter::LevelFilter;
use std::collections::HashMap;
use std::time::Duration;
use tracing::Instrument;

// Define some helper types for the example.

#[derive(Default, Serialize, Deserialize, Clone)]
struct WebError {
    message: String,
}

impl AppInsightsError for WebError {
    fn message(&self) -> Option<String> {
        Some(self.message.clone())
    }

    fn backtrace(&self) -> Option<String> {
        None
    }
}

// Set up the exporter.

let telemetry = AppInsights::default()
    // Accepts an optional connection string.  If None, then no telemetry is sent.
    .with_connection_string(None)
    // Sets the service namespace, name, and instance.  Default is empty.
    .with_service_config("namespace", "name", "servername")
    // Sets the HTTP client to use for sending telemetry.  Default is reqwest async client.
    .with_client(reqwest::Client::new())
    // Sets whether or not live metrics are collected.  Default is false.
    .with_live_metrics(true)
    // Sets whether or not `tracing` events are exported as logs, in or out of a span.  Default is false.
    .with_logs(true)
    // Sets whether or not to install a global meter provider for `opentelemetry::global::meter`.  Default is false.
    .with_metrics(true)
    // Sets the most time `shutdown` and `force_flush` wait for the exporters, across every signal.  Default is 3 seconds.
    .with_shutdown_timeout(Duration::from_secs(3))
    // Sets the sample rate for telemetry.  Default is 1.0.
    .with_sample_rate(1.0)
    // Sets the minimum level of the spans and events this crate exports.  Default is INFO.  It filters spans for every layer,
    // and events only for the export: the layers of your own subscriber get every event their own filters let through.
    .with_minimum_level(LevelFilter::INFO)
    // Sets the subscriber to use for telemetry.  Default is a new subscriber.
    .with_subscriber(tracing_subscriber::registry())
    // Sets the runtime to use for telemetry.  Default is Tokio.
    .with_runtime(opentelemetry_sdk::runtime::Tokio)
    // Sets whether or not to catch panics, and emit a trace for them.  Default is false.  A caught panic answers 500 with
    // `{"status":500,"message":"Internal Server Error"}`, which never quotes the panic's message.
    .with_catch_panic(true)
    // Sets what a caught panic's exception gets of the panic's message.  Default is `PanicMessage::FixedOnly`, which leaves out
    // every message built at run time.  `PanicMessage::redacted(..)` sends every message, through a function of yours first.
    .with_panic_message(PanicMessage::FixedOnly)
    // Sets whether or not to make this telemetry layer a noop.  Default is false.
    .with_noop(true)
    // Sets a function to extract extra fields from the request.  Default is no extra fields.
    .with_field_mapper(|parts| {
        let mut map = HashMap::new();
        map.insert("extra_field".to_owned(), "extra_value".to_owned());
        map
    })
    // Sets a function that turns a caught panic's message into the response's status and JSON body.  Default is the error above.
    // The message can carry anything, so answer with what the client may see.
    .with_panic_mapper(|_panic| {
        (500, WebError { message: "Unexpected error.".into() })
    })
    // Sets a function to determine the success-iness of a status.  Default is (100 - 399 => true).
    .with_success_filter(|status| {
        status.is_success() || status.is_redirection() || status.is_informational() || status == http::StatusCode::NOT_FOUND
    })
    // Sets what each request records as its URL.  Default is the full URI, query string included.
    .with_url_mapper(url_mapper::route_template_or_unmatched)
    // Sets the header the client address is read from, or None for no client address.  Default is `x-forwarded-for`.
    .with_client_address_header(HeaderName::from_static("cf-connecting-ip"))
     // Joins each request to the trace of the caller that sent a W3C `traceparent` header, such as the browser SDK.  Default is false.
     .with_trace_context(true)
     // Records the browser SDK's anonymous `ai_user` and `ai_session` cookie ids on each request.  Default is false.
     .with_browser_session(true)
    // Sets the common error type for the application, and will automatically extract information from handlers that return that error.
    .with_error_type::<WebError>()
    .build_and_set_global_default()
    .unwrap();

// Add the layer to your app.

// You likely will not need to specify `Router<()>` in your implementation.  This is just for the example.
let app: Router<()> = Router::new()
    // ...
    .layer(telemetry.layer());

// Record your own metrics through the global meter provider of this crate's `opentelemetry`.

let invites_sent = axum_insights::exports::opentelemetry::global::meter("app").u64_counter("invites_sent").build();
invites_sent.add(1, &[]);

// Serve the app.  Once the server returns, send the telemetry that is still waiting in a batch with
// `telemetry.shutdown().await` (see "Shutdown" below).

// Then, in a handler, you would use the `tracing` macros to emit telemetry.

use axum::response::IntoResponse;
use axum::Json;
use tracing::{Level, instrument, debug, error, info, warn, event};

// Instrument async handlers to get method-specific tracing.
#[instrument]
async fn handler(Json(body): Json<String>) -> Result<impl IntoResponse, WebError> {
    // Emit events using the `tracing` macros.
    debug!("Debug message");
    info!("Info message");
    warn!("Warn message");
    error!("Error message");
    event!(name: "exception", Level::ERROR, exception.message = "error message");

    // Create new spans using the `tracing` macros.
    let span = tracing::info_span!("DB Query");
    
    db_query().instrument(span).await;
    
    if body == "error" {
        return Err(WebError { message: "Error".to_owned() });
    }

    Ok(())
}

async fn db_query() {
    // ...
}
```

## Signals

Each signal goes to the same Application Insights resource, through the same exporter.

| Signal | Turned on by | What it carries | Where it lands |
|---|---|---|---|
| Traces | a connection string | A request for each HTTP request, and a dependency for every other span.  With logs off, also each `tracing` event inside a span. | `requests` and `dependencies`, and with logs off, `traces` and `exceptions` |
| Logs | `with_logs(true)` | Each `tracing` event at or above the minimum level, in or out of a span.  An event with an `exception.type` or `exception.message` field becomes an exception. | `traces` and `exceptions` |
| Metrics | `with_metrics(true)` | The metrics the app records through `opentelemetry::global::meter`, of this crate's `opentelemetry` version, sent once a minute (or every `OTEL_METRIC_EXPORT_INTERVAL` milliseconds). | `customMetrics` |
| Live metrics | `with_live_metrics(true)` | Request, dependency, and exception rates, and the process's CPU and memory, while someone has the Live Metrics view open. | Live Metrics only, nothing is stored |

### Logs

With logs off, a `tracing` event only reaches Application Insights as part of the span it happened in, so an event outside any span, such as one at startup or in a background task, is never sent.
With `with_logs(true)`, every event is sent as a log instead, through [`opentelemetry-appender-tracing`](https://crates.io/crates/opentelemetry-appender-tracing).
An event inside a request carries the request's operation id, so it shows up with the request in the transaction view.

With logs on, spans are exported without their `tracing` events, so each event lands exactly once.  The events still reach their spans on the way: an error event still marks its
span as failed, and live metrics still counts exceptions.  Turning logs on also changes these:

* Events added through the OpenTelemetry API, such as `OpenTelemetrySpanExt::add_event` or `record_error` on the span's context, are no logs, so they stay on their span, and are
  exported with it, as before.
* An event named `ai.custom` becomes a log message, where on a span the exporter turned it into a custom event.
* An event with an error field recorded as `&dyn Error` becomes an exception, where on a span it became a message with an `exception.message` property.
* A log carries `code.filename`, its source file's name, on top of the `code.filepath`, `code.lineno`, and `code.namespace` a span event carries.
* Logs ignore the sampler set with `with_trace_config`: every event at or above the minimum level is sent, and none carries a sample rate.
* An event with an explicit `parent:` belongs to the span that is current when it happens, not to the parent it names.

Spans and events from the export pipeline itself are left out of the traces and the logs, so sending telemetry never makes more of it.  Those are the spans, the events, and
the `log` records a `tracing-log` bridge turns into events, from the `opentelemetry*` crates and the crates that send for them: `reqwest`, `hyper`, `hyper_util`,
`hyper_rustls`, `h2`, `tokio_util`, `want`, `rustls`, `rustls_platform_verifier`, `mio`, and, with reqwest's `hickory-dns` feature, `hickory_resolver`, `hickory_proto`,
and `hickory_net`.
That leaves out the app's own spans and events from those crates too, such as its own `reqwest` calls and its own I/O.  Other layers on your subscriber still get them.

### Defaults

The new options keep the 0.6 behavior until you turn them on.  The upgrade itself changes a few other things, listed under [Upgrading from 0.6](#upgrading-from-06).

* **Logs are off.**  Turning them on sends every event at or above the minimum level, whatever the trace sampler says, which is more to ingest and pay for, and it moves
  in-span events from the span to the logs.
* **Metrics are off.**  Turning them on installs a global meter provider, which is a process-wide side effect a library shouldn't take on unasked.  Each version of
  `opentelemetry` has its own global, so record through the same version as this crate, or through `axum_insights::exports::opentelemetry`.
* **The URL is the full URI.**  Only the app knows which of its URLs carry something private, so it picks the mapper.
* **The client address comes from `x-forwarded-for`.**  The right header depends on what sits in front of the app.
* **Shutdown waits at most 3 seconds.**  That leaves room inside the 5 to 10 seconds hosts commonly give a process to stop.

## Shutdown

`build_and_set_global_default` returns an `AppInsightsComplete`.  Keep it until the app exits, and once the server returns, await `shutdown` on it.
It sends what is still waiting in a batch (spans wait up to 5 seconds, logs 1 second, and metrics a minute), then shuts down every provider this library installed.
Without it, whatever is still waiting when the process exits is lost.  `force_flush` sends what is waiting, and keeps exporting afterwards.

Both are async.  Await them while the runtime the telemetry was built on still runs, as at the end of `main` below.  They wait on threads of their own, which leaves
the runtime free to run the exporters, so they work the same on the default multi-threaded runtime, on `#[tokio::main(flavor = "current_thread")]`, and on a runtime
with a single worker.  From synchronous code outside the runtime, use `runtime.block_on(telemetry.shutdown())`.  Don't block one of the runtime's own threads on them,
such as with `futures::executor::block_on` inside a current-thread runtime: the exporters need that thread, so nothing is sent.

They never wait longer than the shutdown timeout: 3 seconds by default, set with `with_shutdown_timeout`.
The signals flush at the same time, and if Application Insights doesn't answer in time, the call returns an error naming the signals that didn't finish.
Pick a timeout that fits inside the time your host gives the process to stop, less the time the server takes to finish its requests.
A signal that doesn't finish in time keeps a thread waiting on its exporter, so calling `force_flush` over and over while Application Insights can't be reached piles up threads.
Once the runtime is gone, both fail at once.
Nothing starts until the future is first polled.  After that, dropping it, such as when `tokio::time::timeout` gives up on it, doesn't stop the work: it finishes in the
background.

```rust
use axum::{routing::get, Router};
use axum_insights::AppInsights;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let telemetry = AppInsights::default()
        .with_connection_string(std::env::var("APPLICATIONINSIGHTS_CONNECTION_STRING").ok())
        .with_service_config("namespace", "name", "servername")
        .build_and_set_global_default()?;

    let app = Router::new().route("/", get(|| async { "Hello." })).layer(telemetry.layer());
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await?;

    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;

    // The server has stopped taking requests: send what is still waiting in a batch, and shut down.
    telemetry.shutdown().await
}
```

## Privacy

By default, each request records its full URI, query string included, as `url.full`, and its client IP, from `x-forwarded-for`, as `client.address`.
Application Insights shows them as the request's URL and client IP.

* `with_url_mapper(url_mapper::route_template_or_unmatched)` records the matched route instead, such as `/invite/{token}`, and `<unmatched>` for a request that no route matched,
  so neither the path nor the query string ever leaves the app.  Use this one when a path can carry a secret.
* `with_url_mapper(url_mapper::route_template)` records the matched route too, but a request that no route matched records its path without the query string, path parameters
  included.  No route matches a request that reached the fallback, such as a link with a typo, a trailing slash, or an extra segment.
* `with_url_mapper(url_mapper::path)` records the path without the query string.
* `with_url_mapper(|parts| ...)` records whatever your function returns.
* `with_client_address_header(None)` records no client IP.  `with_client_address_header(HeaderName::from_static("cf-connecting-ip"))` reads it from a header your proxy sets instead.
  The header holds an IP address, or a comma-separated list whose first entry is the client, as `x-forwarded-for` does, and an entry may carry a port.  From an RFC 7239
  `forwarded` header, the `for=` parameter of the first element is read.  Only an IP address is ever recorded: anything else, such as an empty header, records `unknown`.

The route is only known once the router has matched the request, so add the layer with `Router::layer` after the routes, as in the example.  A layer that wraps the router
from outside, such as a `tower::ServiceBuilder` around it, sees no route for any request: `route_template_or_unmatched` then records `<unmatched>` for every request, and
`route_template` records every path.

Nothing else this library records carries the query string: the route (`http.route`) and the operation name hold the route template.  A few things can still carry private data, so check them too:

* the fields your `with_field_mapper` function returns,
* the arguments of a handler you `#[instrument]`, which are recorded on its span (use `#[instrument(skip_all)]`, or `skip(...)`, to leave them out),
* the fields of your own `tracing` events and spans,
* the error body of a failed response, and
* the message of a caught panic, as below.

### Panic messages

With `with_catch_panic(true)`, a caught panic is exported as an exception, and `with_panic_message` sets what the exception carries of the panic's
message:

* `PanicMessage::FixedOnly`, the default, sends the message only when it is a fixed string built into the program, as `Some("...")`: `panic!` or
  `assert!` with a plain message and no arguments, `unwrap()` on a `None`, `unreachable!()`, and `todo!()`.  Every other panic is sent as `None`,
  among them `expect(..)`, `unwrap()` on an `Err`, `assert_eq!`, an index out of bounds, and any message with arguments.
* `PanicMessage::Full` sends the message of every panic, as the panic built it, such as ``called `Result::unwrap()` on an `Err` value: ...``.  That
  is what finds a crash, and it is also whatever the code had at hand: `unwrap()` on an `Err` quotes the error, and `panic!("{x}")` quotes `x`,
  which can be an email address, a token, or someone's details.
* `PanicMessage::redacted(|message| ...)` sends the message of every panic, through your function first.  An app that handles personal data
  should choose this over `Full`, and have the function take out what the app must not keep, such as email addresses and tokens: the exception
  is stored in your Application Insights resource for as long as the resource keeps data, and anyone with access to the resource can read it.
  * The function runs for every panic in the process, not only one that a request's handler caused.
  * It runs on the panicking thread before it unwinds, while the panicking code still holds its locks, so it must not block, or take a lock your
    app may hold, such as a `Mutex` around a list of words to take out: the thread could hang, or the process abort.
  * It must not panic, since a panic inside the panic hook aborts the process.

The panic mapper gets the same text the exception does.  The response body never quotes the panic, unless your panic mapper puts the text there.
This library's panic hook runs the hook that was in place before it, which is Rust's own unless your app set another, and Rust's own prints the
full message to stderr in every mode, so a platform that collects stderr keeps it too.  To scrub stderr as well, set a quieter hook of your own
with `std::panic::set_hook` before `build_and_set_global_default`: this library's hook then runs yours, in place of Rust's.

## TLS

The default `reqwest-client` feature sends telemetry with reqwest 0.13 and its default TLS: rustls, with the aws-lc-rs crypto provider and the platform's certificate
verifier.  Building aws-lc-rs needs a C compiler, and on some targets CMake.

To pick the TLS backend yourself, turn off the default features, turn on `reqwest-client-no-tls`, and turn on a backend in your own reqwest 0.13 dependency, which Cargo
shares with this crate:

```toml
[dependencies]
axum-insights = { version = "0.7", default-features = false, features = ["reqwest-client-no-tls"] }
reqwest = { version = "0.13", default-features = false, features = ["native-tls"] }
```

With reqwest's `rustls-no-provider` feature instead, install a rustls crypto provider, such as `rustls::crypto::ring::default_provider().install_default()`, before
`AppInsights::default()` builds the client.  ring needs a C compiler too, but no CMake.  Without a TLS backend, nothing is sent, since Application Insights only accepts HTTPS.

## Joining the browser's telemetry

Two options, both off by default, join a request to what the Application Insights JavaScript SDK recorded in the browser.

* `with_trace_context(true)` reads the W3C `traceparent` header, and `tracestate` when present, that the SDK adds to its `fetch` calls.  The request then shares the
  browser's operation id, and its parent is the browser's `fetch` dependency.  A missing or malformed header starts a trace of its own, as before.  Any client can send the
  header, so it only ever sets the parent link: its sampled flag is ignored, so a client cannot keep its own requests out of the export.  The `Request-Id` header is not read.
  If you bring your own sampler with `with_trace_config`, a request that carries a valid header is a sampled remote child under `ParentBased`, and a `TraceIdRatioBased` root decides by
  a hash of the trace id the caller chose.
* `with_browser_session(true)` reads the SDK's `ai_user` and `ai_session` cookies, and no other cookie.  Each holds `<id>|<more fields>`; the part before the first `|` is recorded as
  the request's `ai.user.id` or `ai.session.id` tag, when it is 1 to 64 characters from `A-Z a-z 0-9 + / = _ -`, and the cookie is ignored otherwise.  The ids are random and
  anonymous, so they are never recorded as the authenticated user (`user.id`).

## Upgrading to 0.7.2

0.7.2 adds the two options above, and nothing changes until you turn one on.  It also fixes two panics in the request path.  A panic mapper whose status is not an HTTP status (under 100 or over 999), or whose error will not serialize, used to panic
the middleware itself; the request now answers 500 with the default body.  An error type that will not serialize, on a failed response, used to panic too; the response now
goes through with its own body, and only the span's `otel.status_description` is empty.

## Upgrading to 0.7.1

0.7.1 changes two things that 0.7.0 and 0.6 both did, and adds one option.

* **The minimum level filters events only for the export.**  `with_minimum_level` used to filter the whole subscriber, so the layers you passed to
  `with_subscriber`, such as a `fmt` layer that prints to stderr, never saw an event below it.  Now your layers get every event their own filters let
  through, and only the export leaves out the events below the minimum level.  A layer with no filter of its own now gets DEBUG and TRACE events too,
  from every crate, so give it one, such as `fmt::layer().with_filter(LevelFilter::INFO)` or an `EnvFilter`.  Spans are filtered for every layer, as
  before: a span below the minimum level never exists, so `Span::current()` is always a span the export knows, and your layers don't see DEBUG
  spans either.  A filter over your whole subscriber, such as a `LevelFilter` or an `EnvFilter` added with `.with(..)`, still filters the export too.
  Without layers of your own, nothing changes.
* **A caught panic's answer.**  Without a panic mapper, a caught panic answers 500 with `{"status":500,"message":"Internal Server Error"}`, as
  `application/json`.  0.7.0 and 0.6 put the panic's message in the body, as `A panic occurred: Some("...").`, in JSON with a trailing comma that a
  strict parser refuses.  The panic is still exported as an exception, with its message only when that message is a fixed string built into the
  program, as before.  With `with_error_type`, an error type that parses the new body now exports the 500 with its message, where it used to export
  the error type's default.
* **Panic messages, by choice.**  `with_panic_message` sets what a caught panic's exception carries of its message.  The default,
  `PanicMessage::FixedOnly`, sends what 0.7.0 sent, so nothing changes until you choose `PanicMessage::Full`, or `PanicMessage::redacted(..)`
  for an app that handles personal data.  [Panic messages](#panic-messages) says what each sends.

## Upgrading from 0.6

The new options are off by default, but the upgrade itself changes a few things.

* **Span status.**  A span of your own sets its status message with `otel.status_description`.  `otel.status_message` is no longer read, and lands as a plain property.
* **Context.**  `opentelemetry::Context::current()` follows the entered `tracing` span, which matters if you propagate context by hand.
* **Exporter.**  Failed uploads are retried, and live metrics reports the process's CPU and memory, not the machine's.
* **TLS.**  The default client uses rustls with aws-lc-rs, where 0.6, through reqwest 0.12, used native-tls, which is OpenSSL on Linux.  See [TLS](#tls).
* **Rust.**  Rust 1.95 or later is required.
* **A refused build.**  When the process already has a global subscriber, `build_and_set_global_default` returns the error and changes nothing else, where 0.6 had
  already replaced the global tracer provider.
* **Client address.**  Only an IP address is recorded as the client address.  A header whose first entry is empty or isn't an IP address records `unknown`, where 0.6
  recorded the entry as it was.

## Acknowledgements

This library depends on individual efforts of other maintainers such as:
* [opentelemetry-application-insights](https://github.com/frigus02/opentelemetry-application-insights) by [@frigus02](https://github.com/frigus02).
* [appinsights-rs](https://github.com/dmolokanov/appinsights-rs) by [@dmolokanov](https://github.com/dmolokanov).

## Test

```bash
cargo test
```