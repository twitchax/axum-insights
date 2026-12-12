//! # axum-insights
//!
//! An [Azure Application Insights](https://docs.microsoft.com/en-us/azure/azure-monitor/app/app-insights-overview)
//! exporter for [axum](https://github.com/tokio-rs/axum) via [`tracing`](https://github.com/tokio-rs/tracing).
//!
//! ## Example
//!
//! The following example is a "complete" example, which means that it includes all of the optional features of this library.
//!
//! ```
//! use serde::{Serialize, Deserialize};
//! use axum::Router;
//! use axum::http::HeaderName;
//! use axum_insights::AppInsights;
//! use axum_insights::AppInsightsError;
//! use axum_insights::PanicMessage;
//! use axum_insights::url_mapper;
//! use tracing_subscriber::filter::LevelFilter;
//! use std::collections::HashMap;
//! use std::time::Duration;
//! use tracing::Instrument;
//!
//! // Define some helper types for the example.
//!
//! #[derive(Default, Serialize, Deserialize, Clone)]
//! struct WebError {
//!     message: String,
//! }
//!
//! impl AppInsightsError for WebError {
//!     fn message(&self) -> Option<String> {
//!         Some(self.message.clone())
//!     }
//!
//!     fn backtrace(&self) -> Option<String> {
//!         None
//!     }
//! }
//!
//! // Set up the exporter.
//!
//! let telemetry = AppInsights::default()
//!     // Accepts an optional connection string.  If None, then no telemetry is sent.
//!     .with_connection_string(None)
//!     // Sets the service namespace, name, and instance.  Default is empty.
//!     .with_service_config("namespace", "name", "servername")
//!     // Sets the HTTP client to use for sending telemetry.  Default is reqwest async client.
//!     .with_client(reqwest::Client::new())
//!     // Sets whether or not live metrics are collected.  Default is false.
//!     .with_live_metrics(true)
//!     // Sets whether or not `tracing` events are exported as logs, in or out of a span.  Default is false.
//!     .with_logs(true)
//!     // Sets whether or not to install a global meter provider for `opentelemetry::global::meter`.  Default is false.
//!     .with_metrics(true)
//!     // Sets the most time `shutdown` and `force_flush` wait for the exporters, across every signal.  Default is 3 seconds.
//!     .with_shutdown_timeout(Duration::from_secs(3))
//!     // Sets the sample rate for telemetry.  Default is 1.0.
//!     .with_sample_rate(1.0)
//!     // Sets the minimum level of the spans and events this crate exports.  Default is INFO.  It filters spans for every layer,
//!     // and events only for the export: the layers of your own subscriber get every event their own filters let through.
//!     .with_minimum_level(LevelFilter::INFO)
//!     // Sets the subscriber to use for telemetry.  Default is a new subscriber.
//!     .with_subscriber(tracing_subscriber::registry())
//!     // Sets the runtime to use for telemetry.  Default is Tokio.
//!     .with_runtime(opentelemetry_sdk::runtime::Tokio)
//!     // Sets whether or not to catch panics, and emit a trace for them.  Default is false.  A caught panic answers 500 with
//!     // `{"status":500,"message":"Internal Server Error"}`, which never quotes the panic's message.
//!     .with_catch_panic(true)
//!     // Sets what a caught panic's exception gets of the panic's message.  Default is `PanicMessage::FixedOnly`, which leaves out
//!     // every message built at run time.  `PanicMessage::redacted(..)` sends every message, through a function of yours first.
//!     .with_panic_message(PanicMessage::FixedOnly)
//!     // Sets whether or not to make this telemetry layer a noop.  Default is false.
//!     .with_noop(true)
//!     // Sets a function to extract extra fields from the request.  Default is no extra fields.
//!     .with_field_mapper(|parts| {
//!         let mut map = HashMap::new();
//!         map.insert("extra_field".to_owned(), "extra_value".to_owned());
//!         map
//!     })
//!     // Sets a function that turns a caught panic's message into the response's status and JSON body.  Default is the error above.
//!     // The message can carry anything, so answer with what the client may see.
//!     .with_panic_mapper(|_panic| {
//!         (500, WebError { message: "Unexpected error.".into() })
//!     })
//!     // Sets a function to determine the success-iness of a status.  Default is (100 - 399 => true).
//!     .with_success_filter(|status| {
//!         status.is_success() || status.is_redirection() || status.is_informational() || status == http::StatusCode::NOT_FOUND
//!     })
//!     // Sets what each request records as its URL.  Default is the full URI, query string included.
//!     .with_url_mapper(url_mapper::route_template_or_unmatched)
//!     // Sets the header the client address is read from, or None for no client address.  Default is `x-forwarded-for`.
//!     .with_client_address_header(HeaderName::from_static("cf-connecting-ip"))
//!     // Joins each request to the trace of the caller that sent a W3C `traceparent` header, such as the browser SDK.  Default is false.
//!     .with_trace_context(true)
//!     // Records the browser SDK's anonymous `ai_user` and `ai_session` cookie ids on each request.  Default is false.
//!     .with_browser_session(true)
//!     // Sets the common error type for the application, and will automatically extract information from handlers that return that error.
//!     .with_error_type::<WebError>()
//!     .build_and_set_global_default()
//!     .unwrap();
//!
//! // Add the layer to your app.
//!
//! // You likely will not need to specify `Router<()>` in your implementation.  This is just for the example.
//! let app: Router<()> = Router::new()
//!     // ...
//!     .layer(telemetry.layer());
//!
//! // Record your own metrics through the global meter provider of this crate's `opentelemetry`.
//!
//! let invites_sent = axum_insights::exports::opentelemetry::global::meter("app").u64_counter("invites_sent").build();
//! invites_sent.add(1, &[]);
//!
//! // Serve the app.  Once the server returns, send the telemetry that is still waiting in a batch with
//! // `telemetry.shutdown().await` (see "Shutdown" below).
//!
//! // Then, in a handler, you would use the `tracing` macros to emit telemetry.
//!
//! use axum::response::IntoResponse;
//! use axum::Json;
//! use tracing::{Level, instrument, debug, error, info, warn, event};
//!
//! // Instrument async handlers to get method-specific tracing.
//! #[instrument]
//! async fn handler(Json(body): Json<String>) -> Result<impl IntoResponse, WebError> {
//!     // Emit events using the `tracing` macros.
//!     debug!("Debug message");
//!     info!("Info message");
//!     warn!("Warn message");
//!     error!("Error message");
//!     event!(name: "exception", Level::ERROR, exception.message = "error message");
//!
//!     // Create new spans using the `tracing` macros.
//!     let span = tracing::info_span!("DB Query");
//!     
//!     db_query().instrument(span).await;
//!     
//!     if body == "error" {
//!         return Err(WebError { message: "Error".to_owned() });
//!     }
//!
//!     Ok(())
//! }
//!
//! async fn db_query() {
//!     // ...
//! }
//! ```

// Directives.

#![warn(rustdoc::broken_intra_doc_links, rust_2018_idioms, clippy::all, missing_docs)]

use std::{
    any::Any,
    backtrace::Backtrace,
    borrow::Cow,
    collections::HashMap,
    error::Error,
    future::Future,
    net::{IpAddr, SocketAddr},
    panic::{self, AssertUnwindSafe},
    sync::{mpsc::RecvTimeoutError, Arc, Once},
    task::{Context, Poll},
    time::{Duration, Instant},
};

use axum::{body::Body, extract::MatchedPath, response::Response, RequestPartsExt};
use futures::{future::BoxFuture, FutureExt};
use http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use http_body_util::BodyExt;
use hyper::Request;
use opentelemetry::{
    propagation::TextMapPropagator,
    trace::{SpanContext, SpanId, TraceContextExt, TraceFlags, TraceId, TracerProvider},
    InstrumentationScope, Key, KeyValue,
};
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_application_insights::{Exporter, HttpClient, LiveMetricsSpanProcessor};
use opentelemetry_http::HeaderExtractor;
use opentelemetry_sdk::{
    error::OTelSdkResult,
    logs::{log_processor_with_async_runtime::BatchLogProcessor, SdkLoggerProvider},
    metrics::{periodic_reader_with_async_runtime::PeriodicReader, SdkMeterProvider},
    propagation::TraceContextPropagator,
    runtime::{RuntimeChannel, Tokio},
    trace::{span_processor_with_async_runtime::BatchSpanProcessor, Config, IdGenerator, SdkTracer, SdkTracerProvider, SpanData, SpanProcessor},
    Resource,
};
use serde::{de::DeserializeOwned, Serialize};
use tower::{Layer, Service};
use tracing::{Dispatch, Instrument, Level, Metadata, Span, Subscriber};
use tracing_opentelemetry::OpenTelemetrySpanExt;
use tracing_subscriber::{
    filter::{filter_fn, FilterFn, LevelFilter},
    prelude::__tracing_subscriber_SubscriberExt,
    registry::LookupSpan,
    Layer as _, Registry,
};

// Re-exports.

/// Re-exports of the dependencies of this crate.
///
/// Generally, you can use some of these modules to get at relevant types you may need.
/// One big exception is proc-macros such as `#[instrument]`, which are not re-exported.
/// In those cases, you will need to explicitly add a dependency for [`tracing`](https://github.com/tokio-rs/tracing).
pub mod exports {
    pub use opentelemetry;
    pub use opentelemetry_application_insights;
    #[cfg(feature = "reqwest-client-no-tls")]
    pub use reqwest;
    pub use serde;
    pub use tracing;
    pub use tracing_opentelemetry;
    pub use tracing_subscriber;
}

// URL mappers.

/// Ready-made URL mappers for [`AppInsights::with_url_mapper`].
///
/// By default, each request records its full URI as `url.full`, query string included.  A query string or a path parameter can
/// carry something private, such as an invite token, and these mappers record less of the URI.  When a path can carry a secret,
/// use [`url_mapper::route_template_or_unmatched`]: it is the only one that never records a path.
///
/// The route is only known once the router has matched the request, so add the layer with [`axum::Router::layer`] after the
/// routes.  A layer that wraps the router from outside, such as a `tower::ServiceBuilder` around it, sees no route for any request.
///
/// ```
/// use axum_insights::{url_mapper, AppInsights, Ready};
///
/// let i: AppInsights<Ready> = AppInsights::default()
///     .with_connection_string(None)
///     .with_service_config("namespace", "name", "servername")
///     .with_url_mapper(url_mapper::route_template_or_unmatched);
/// ```
pub mod url_mapper {
    use axum::extract::MatchedPath;
    use http::request::Parts;

    /// What [`route_template_or_unmatched`] records for a request that no route matched.
    pub const UNMATCHED: &str = "<unmatched>";

    /// Records the route that matched the request, such as `/invite/{token}`, or [`UNMATCHED`] when no route matched, so neither
    /// the path nor the query string is ever recorded.
    ///
    /// No route matches a request that reached the fallback, such as a link with a typo, a trailing slash, or an extra segment.
    /// No route matches any request when the layer wraps the router from outside, so every request records [`UNMATCHED`] then.
    pub fn route_template_or_unmatched(parts: &Parts) -> String {
        parts.extensions.get::<MatchedPath>().map_or(UNMATCHED, MatchedPath::as_str).to_owned()
    }

    /// Records the route that matched the request, such as `/invite/{token}`, or the request's path without the query string when
    /// no route matched.
    ///
    /// The path, path parameters included, is recorded for a request that reached the fallback, such as a link with a typo, a
    /// trailing slash, or an extra segment, and for every request when the layer wraps the router from outside.  When a path can
    /// carry a secret, use [`route_template_or_unmatched`] instead.
    pub fn route_template(parts: &Parts) -> String {
        parts.extensions.get::<MatchedPath>().map_or_else(|| path(parts), |matched_path| matched_path.as_str().to_owned())
    }

    /// Records the request's path without the query string.
    pub fn path(parts: &Parts) -> String {
        parts.uri.path().to_owned()
    }
}

// Traits.

/// A trait that extracts relevant information from a global error type.
///
/// A type that implements this trait can be used as the `E` type parameter for [`AppInsights`].
/// It is usually set via [`AppInsights::with_error_type`].
///
/// ```
/// use axum_insights::AppInsights;
/// use axum_insights::AppInsightsError;
///
/// struct WebError {
///     message: String,
/// }
///
/// impl AppInsightsError for WebError {
///     fn message(&self) -> Option<String> {
///         Some(self.message.clone())
///     }
///
///     fn backtrace(&self) -> Option<String> {
///         None
///     }
/// }
///
/// let telemetry_layer = AppInsights::default()
///     .with_connection_string(None)
///     .with_service_config("namespace", "name", "servername")
///     .with_error_type::<WebError>()
///     .build_and_set_global_default()
///     .unwrap()
///     .layer();
/// ```
///
/// If your handlers all return a type that implements this trait, then you can use the [`AppInsightsLayer`] to automatically
/// instrument all of your handlers to extract some of the error information from your error type (only attempts the extraction
/// for 400s and 500s).
///
/// Implementing this trait allows the [`AppInsightsLayer`] to extract the error message and backtrace from your error type,
/// and add that information to the resulting traces.
pub trait AppInsightsError {
    /// The message of the error.
    fn message(&self) -> Option<String>;
    /// The backtrace of the error.
    fn backtrace(&self) -> Option<String>;
}

impl AppInsightsError for () {
    fn message(&self) -> Option<String> {
        None
    }

    fn backtrace(&self) -> Option<String> {
        None
    }
}

// Types.

/// The base state of the [`AppInsights`] builder struct.
pub struct Base;

/// The state of the [`AppInsights`] builder struct after a connection string has been set.
pub struct WithConnectionString;

/// The state of the [`AppInsights`] builder struct after a connection string and service config have been set.
pub struct Ready;

/// What a caught panic's exception, and the panic mapper, get of the panic's message.  Set it with
/// [`AppInsights::with_panic_message`].
///
/// A panic's message can carry anything the app had at hand when it panicked, such as a secret or someone's details, and the
/// exception goes to the app's Application Insights resource, where it is kept.  So the default sends only messages that are
/// fixed strings, built into the program.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub enum PanicMessage {
    /// The message, as `Some("...")`, only when it is a fixed string built into the program: `panic!` or `assert!` with a plain
    /// message and no arguments, `unwrap()` on a `None`, `unreachable!()`, and `todo!()`.  Every other panic gets `None`, among
    /// them `expect(..)`, `unwrap()` on an `Err`, `assert_eq!`, an index out of bounds, and any message with arguments.  The
    /// default.
    #[default]
    FixedOnly,
    /// The message of every panic, as the panic built it, such as ``called `Result::unwrap()` on an `Err` value: ...``.  A panic
    /// whose payload is not a string, as `std::panic::panic_any` can make, gets `Box<dyn Any>`, as Rust's own message says.
    Full,
    /// The message of every panic, as [`PanicMessage::Full`] gives it, passed through the app's function first.  Make it with
    /// [`PanicMessage::redacted`].
    Redacted(PanicRedactor),
}

/// The app's function that [`PanicMessage::Redacted`] passes each panic's message through.  Only [`PanicMessage::redacted`]
/// makes one.
#[derive(Clone)]
pub struct PanicRedactor(
    // Private, so that what the function takes and holds can change without breaking an app.  Neither of these compiles:
    //
    /// ```compile_fail,E0308
    /// use std::sync::Arc;
    ///
    /// let redacted = axum_insights::PanicMessage::Redacted(Arc::new(|message: &str| message.to_owned()));
    /// ```
    ///
    /// ```compile_fail,E0603
    /// use std::sync::Arc;
    ///
    /// let redactor = axum_insights::PanicRedactor(Arc::new(|message: &str| message.to_owned()));
    /// ```
    Arc<dyn Fn(&str) -> String + Send + Sync + 'static>,
);

impl std::fmt::Debug for PanicRedactor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PanicRedactor(..)")
    }
}

impl PanicMessage {
    /// The message of every panic, passed through `redact` before it is exported or given to the panic mapper.
    ///
    /// * `redact` runs in the panic hook for every panic in the process, not only one that a request's handler caused, and
    ///   again before the panic mapper, so it should give the same answer for the same message.
    /// * The hook runs on the panicking thread before it unwinds, while the panicking code still holds its locks.  So `redact`
    ///   must not block, or take a lock the app may hold, such as a `Mutex` around a list of words to take out: the thread
    ///   could hang, or the process abort.
    /// * It must not panic, since a panic inside a panic hook aborts the process.
    ///
    /// It doesn't reach Rust's own panic hook, which prints the full message to stderr.  An app that wants stderr scrubbed
    /// too sets a quieter hook of its own with `std::panic::set_hook` before [`AppInsights::build_and_set_global_default`].
    /// This crate's hook then runs that one, in place of Rust's.
    pub fn redacted(redact: impl Fn(&str) -> String + Send + Sync + 'static) -> Self {
        Self::Redacted(PanicRedactor(Arc::new(redact)))
    }

    /// What this choice gives for a panic whose payload is `payload`.
    fn describe(&self, payload: &(dyn Any + Send)) -> String {
        match self {
            Self::FixedOnly => format!("{:?}", payload.downcast_ref::<&str>()),
            Self::Full => full_message(payload).to_owned(),
            Self::Redacted(PanicRedactor(redact)) => redact(full_message(payload)),
        }
    }
}

/// The message a panic built, read from its payload: a `&'static str` for a fixed string, and a `String` for one built at run
/// time.
fn full_message(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("Box<dyn Any>")
}

type OptionalPanicMapper<E> = Option<Arc<dyn Fn(String) -> (u16, E) + Send + Sync + 'static>>;
/// Which of the request's browser-sent correlation signals the middleware reads.  Both are off by default.
#[derive(Clone, Copy, Debug, Default)]
struct Correlation {
    trace_context: bool,
    browser_session: bool,
}

type OptionalFieldMapper = Option<Arc<dyn Fn(&http::request::Parts) -> HashMap<String, String> + Send + Sync + 'static>>;
type OptionalSuccessFilter = Option<Arc<dyn Fn(StatusCode) -> bool + Send + Sync + 'static>>;
type OptionalUrlMapper = Option<Arc<dyn Fn(&http::request::Parts) -> String + Send + Sync + 'static>>;

/// One signal's provider operation, such as shutting down the logger provider, given the time it may take.
type ProviderOperation = (&'static str, Box<dyn FnOnce(Duration) -> OTelSdkResult + Send + 'static>);

/// How long [`AppInsightsComplete::shutdown`] and [`AppInsightsComplete::force_flush`] wait for the exporters, unless
/// [`AppInsights::with_shutdown_timeout`] says otherwise.
const DEFAULT_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(3);

/// The complete [`AppInsights`] builder struct.
///
/// This struct is returned from [`AppInsights::build_and_set_global_default`], and it is used to create the [`AppInsightsLayer`].
/// Keep it until the app exits, so that [`AppInsightsComplete::shutdown`] can send the telemetry that is still waiting in a batch.
pub struct AppInsightsComplete<P, E> {
    is_noop: bool,
    field_mapper: OptionalFieldMapper,
    panic_mapper: OptionalPanicMapper<P>,
    panic_message: PanicMessage,
    success_filter: OptionalSuccessFilter,
    url_mapper: OptionalUrlMapper,
    client_address_header: Option<HeaderName>,
    correlation: Correlation,
    tracer_provider: Option<SdkTracerProvider>,
    logger_provider: Option<SdkLoggerProvider>,
    meter_provider: Option<SdkMeterProvider>,
    shutdown_timeout: Duration,
    _phantom: std::marker::PhantomData<E>,
}

/// The main telemetry struct.
///
/// Refer to the top-level documentation for usage information.
#[cfg(feature = "reqwest-client-no-tls")]
pub struct AppInsights<S = Base, C = reqwest::Client, R = Tokio, U = Registry, P = (), E = ()> {
    connection_string: Option<String>,
    config: Config,
    client: C,
    enable_live_metrics: bool,
    enable_logs: bool,
    enable_metrics: bool,
    shutdown_timeout: Duration,
    client_address_header: Option<HeaderName>,
    correlation: Correlation,
    url_mapper: OptionalUrlMapper,
    sample_rate: f64,
    batch_runtime: R,
    minimum_level: LevelFilter,
    subscriber: Option<U>,
    should_catch_panic: bool,
    panic_message: PanicMessage,
    is_noop: bool,
    field_mapper: OptionalFieldMapper,
    panic_mapper: OptionalPanicMapper<P>,
    success_filter: OptionalSuccessFilter,
    _phantom1: std::marker::PhantomData<S>,
    _phantom2: std::marker::PhantomData<E>,
}

#[cfg(feature = "reqwest-client-no-tls")]
impl Default for AppInsights<Base> {
    fn default() -> Self {
        Self {
            connection_string: None,
            config: Config::default(),
            client: reqwest::Client::new(),
            enable_live_metrics: false,
            enable_logs: false,
            enable_metrics: false,
            shutdown_timeout: DEFAULT_SHUTDOWN_TIMEOUT,
            client_address_header: Some(HeaderName::from_static("x-forwarded-for")),
            correlation: Correlation::default(),
            url_mapper: None,
            sample_rate: 1.0,
            batch_runtime: Tokio,
            minimum_level: LevelFilter::INFO,
            subscriber: None,
            should_catch_panic: false,
            panic_message: PanicMessage::FixedOnly,
            is_noop: false,
            field_mapper: None,
            panic_mapper: None,
            success_filter: None,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }
}

/// The main telemetry struct.
///
/// Refer to the top-level documentation for usage information.
#[cfg(not(feature = "reqwest-client-no-tls"))]
pub struct AppInsights<S = Base, C = NoopClient, R = Tokio, U = Registry, P = (), E = ()> {
    connection_string: Option<String>,
    config: Config,
    client: C,
    enable_live_metrics: bool,
    enable_logs: bool,
    enable_metrics: bool,
    shutdown_timeout: Duration,
    client_address_header: Option<HeaderName>,
    correlation: Correlation,
    url_mapper: OptionalUrlMapper,
    sample_rate: f64,
    batch_runtime: R,
    minimum_level: LevelFilter,
    subscriber: Option<U>,
    should_catch_panic: bool,
    panic_message: PanicMessage,
    is_noop: bool,
    field_mapper: OptionalFieldMapper,
    panic_mapper: OptionalPanicMapper<P>,
    success_filter: OptionalSuccessFilter,
    _phantom1: std::marker::PhantomData<S>,
    _phantom2: std::marker::PhantomData<E>,
}

#[cfg(not(feature = "reqwest-client-no-tls"))]
impl Default for AppInsights<Base> {
    fn default() -> Self {
        Self {
            connection_string: None,
            config: Config::default(),
            client: NoopClient,
            enable_live_metrics: false,
            enable_logs: false,
            enable_metrics: false,
            shutdown_timeout: DEFAULT_SHUTDOWN_TIMEOUT,
            client_address_header: Some(HeaderName::from_static("x-forwarded-for")),
            correlation: Correlation::default(),
            url_mapper: None,
            sample_rate: 1.0,
            batch_runtime: Tokio,
            minimum_level: LevelFilter::INFO,
            subscriber: None,
            should_catch_panic: false,
            panic_message: PanicMessage::FixedOnly,
            is_noop: false,
            field_mapper: None,
            panic_mapper: None,
            success_filter: None,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }
}

impl<C, R, U, P, E> AppInsights<Base, C, R, U, P, E> {
    /// Sets the connection string to use for telemetry.
    ///
    /// If this is not set, then no telemetry will be sent.
    ///
    /// ```
    /// use axum_insights::{AppInsights, WithConnectionString};
    ///
    /// let i: AppInsights<WithConnectionString> = AppInsights::default().with_connection_string(None);
    /// ```
    pub fn with_connection_string(self, connection_string: impl Into<Option<String>>) -> AppInsights<WithConnectionString, C, R, U, P, E> {
        AppInsights {
            connection_string: connection_string.into(),
            config: self.config,
            client: self.client,
            enable_live_metrics: self.enable_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate: self.sample_rate,
            batch_runtime: self.batch_runtime,
            minimum_level: self.minimum_level,
            subscriber: self.subscriber,
            should_catch_panic: self.should_catch_panic,
            panic_message: self.panic_message,
            is_noop: self.is_noop,
            field_mapper: self.field_mapper,
            panic_mapper: self.panic_mapper,
            success_filter: self.success_filter,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }
}

impl<C, R, U, P, E> AppInsights<WithConnectionString, C, R, U, P, E> {
    /// Sets the service namespace and name.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername");
    /// ```
    ///
    /// This is a convenience method for [`AppInsights::with_trace_config`].
    pub fn with_service_config(self, namespace: impl AsRef<str>, name: impl AsRef<str>, servername: impl AsRef<str>) -> AppInsights<Ready, C, R, U, P> {
        let mut config = Config::default();
        config.resource = Cow::Owned(
            Resource::builder_empty()
                .with_attributes([
                    KeyValue::new("service.namespace", namespace.as_ref().to_owned()),
                    KeyValue::new("service.name", name.as_ref().to_owned()),
                    // KeyValue::new("ai.cloud.roleInstance", server_name.clone()), // Azure-specific resource attribute
                    KeyValue::new("service.instance.id", servername.as_ref().to_owned()), // General OpenTelemetry attribute
                ])
                .build(),
        );

        AppInsights {
            connection_string: self.connection_string,
            config,
            client: self.client,
            enable_live_metrics: self.enable_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate: self.sample_rate,
            batch_runtime: self.batch_runtime,
            minimum_level: self.minimum_level,
            subscriber: self.subscriber,
            should_catch_panic: self.should_catch_panic,
            panic_message: self.panic_message,
            is_noop: self.is_noop,
            field_mapper: self.field_mapper,
            panic_mapper: self.panic_mapper,
            success_filter: self.success_filter,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }

    /// Sets the trace config to use for telemetry.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    /// use opentelemetry_sdk::trace::Config;
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_trace_config(Config::default());
    /// ```
    pub fn with_trace_config(self, config: Config) -> AppInsights<Ready, C, R, U, P> {
        AppInsights {
            connection_string: self.connection_string,
            config,
            client: self.client,
            enable_live_metrics: self.enable_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate: self.sample_rate,
            batch_runtime: self.batch_runtime,
            minimum_level: self.minimum_level,
            subscriber: self.subscriber,
            should_catch_panic: self.should_catch_panic,
            panic_message: self.panic_message,
            is_noop: self.is_noop,
            field_mapper: self.field_mapper,
            panic_mapper: self.panic_mapper,
            success_filter: self.success_filter,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }
}

impl<C, R, U, P, E> AppInsights<Ready, C, R, U, P, E> {
    /// Sets the HTTP client to use for sending telemetry.  The default is reqwest async client.
    ///
    /// Any type that implements [`HttpClient`] works.  It should be an
    /// async client that runs on the runtime given to [`AppInsights::with_runtime`], since the exporters send from that runtime.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_client(reqwest::Client::new());
    /// ```
    pub fn with_client<T>(self, client: T) -> AppInsights<Ready, T, R, U, P, E> {
        AppInsights {
            connection_string: self.connection_string,
            config: self.config,
            client,
            enable_live_metrics: self.enable_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate: self.sample_rate,
            batch_runtime: self.batch_runtime,
            minimum_level: self.minimum_level,
            subscriber: self.subscriber,
            should_catch_panic: self.should_catch_panic,
            panic_message: self.panic_message,
            is_noop: self.is_noop,
            field_mapper: self.field_mapper,
            panic_mapper: self.panic_mapper,
            success_filter: self.success_filter,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }

    /// Sets whether or not live metrics should be collected.  The default is false.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_client(reqwest::Client::new())
    ///     .with_live_metrics(true);
    /// ```
    pub fn with_live_metrics(self, should_collect_live_metrics: bool) -> AppInsights<Ready, C, R, U, P, E> {
        AppInsights {
            connection_string: self.connection_string,
            config: self.config,
            client: self.client,
            enable_live_metrics: should_collect_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate: self.sample_rate,
            batch_runtime: self.batch_runtime,
            minimum_level: self.minimum_level,
            subscriber: self.subscriber,
            should_catch_panic: self.should_catch_panic,
            panic_message: self.panic_message,
            is_noop: self.is_noop,
            field_mapper: self.field_mapper,
            panic_mapper: self.panic_mapper,
            success_filter: self.success_filter,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }

    /// Sets whether or not `tracing` events are exported as Application Insights logs ("trace" items).  The default is false.
    ///
    /// With logs on, every `tracing` event is exported once, as a log, whether or not it happens inside a span: events outside
    /// any span, such as startup or a background job, reach Application Insights too.  An event inside a request carries that
    /// request's operation id.  An event that has an `exception.type` or `exception.message` field is exported as an exception.
    ///
    /// Spans are then exported without their `tracing` events, so nothing lands twice.  Turning logs on also changes these:
    ///
    /// * Events added through the OpenTelemetry API, such as `OpenTelemetrySpanExt::add_event` or `record_error` on the span's
    ///   context, are no logs, so they stay on their span, and are exported with it, as before.
    /// * An event named `ai.custom` becomes a log message, where on a span it became a custom event.
    /// * An event with an error field recorded as `&dyn Error` becomes an exception, where on a span it became a message with an
    ///   `exception.message` property.
    /// * A log carries `code.filename`, its source file's name, on top of the `code.filepath`, `code.lineno`, and `code.namespace`
    ///   a span event carries.
    /// * Logs ignore the sampler set with [`AppInsights::with_trace_config`]: every event at or above the minimum level is sent,
    ///   and none carries a sample rate.
    /// * An event with an explicit `parent:` belongs to the span that is current when it happens, not to the parent it names.
    ///
    /// With logs off, as before, an event inside a span is exported with that span, and an event outside any span is dropped.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_logs(true);
    /// ```
    pub fn with_logs(self, should_export_logs: bool) -> AppInsights<Ready, C, R, U, P, E> {
        AppInsights { enable_logs: should_export_logs, ..self }
    }

    /// Sets whether or not to install a global meter provider that exports to Application Insights.  The default is false.
    ///
    /// With metrics on, the app can record its own metrics through [`opentelemetry::global::meter`], and they are exported
    /// as Application Insights metrics (`customMetrics`) once a minute, or at the interval in `OTEL_METRIC_EXPORT_INTERVAL`.
    /// Each version of `opentelemetry` has its own global, so record through the version this crate uses, which
    /// [`exports::opentelemetry`] re-exports.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_metrics(true);
    /// ```
    pub fn with_metrics(self, should_export_metrics: bool) -> AppInsights<Ready, C, R, U, P, E> {
        AppInsights {
            enable_metrics: should_export_metrics,
            ..self
        }
    }

    /// Sets the most time [`AppInsightsComplete::shutdown`] and [`AppInsightsComplete::force_flush`] wait for the exporters,
    /// across every signal.  The default is 3 seconds.
    ///
    /// The signals flush at the same time, and the call returns once they finish or this time runs out, whichever comes first,
    /// even if Application Insights never answers.  Pick a time that fits inside the time your host gives the process to stop
    /// (often 5 to 10 seconds), less the time the server takes to finish its requests.
    ///
    /// [`Duration::MAX`] means no limit, and [`Duration::ZERO`] gives up at once.
    ///
    /// ```
    /// use std::time::Duration;
    ///
    /// use axum_insights::{AppInsights, Ready};
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_shutdown_timeout(Duration::from_secs(5));
    /// ```
    pub fn with_shutdown_timeout(self, shutdown_timeout: Duration) -> AppInsights<Ready, C, R, U, P, E> {
        AppInsights { shutdown_timeout, ..self }
    }

    /// Sets the sample rate for telemetry.  The default is 1.0.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_sample_rate(1.0);
    /// ```
    pub fn with_sample_rate(self, sample_rate: f64) -> AppInsights<Ready, C, R, U, P, E> {
        AppInsights {
            connection_string: self.connection_string,
            config: self.config,
            client: self.client,
            enable_live_metrics: self.enable_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate,
            batch_runtime: self.batch_runtime,
            minimum_level: self.minimum_level,
            subscriber: self.subscriber,
            should_catch_panic: self.should_catch_panic,
            panic_message: self.panic_message,
            is_noop: self.is_noop,
            field_mapper: self.field_mapper,
            panic_mapper: self.panic_mapper,
            success_filter: self.success_filter,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }

    /// Sets the minimum level of the spans and events this crate exports, as traces, logs, and live metrics.  The default is INFO.
    ///
    /// It filters spans for every layer, and events only for the export.
    ///
    /// * A span below the minimum level never exists, for this crate's layers or the app's own, so `Span::current()` is always a
    ///   span the export knows, and work handed off with it, such as with `in_current_span`, keeps its request.
    /// * An event below the minimum level is left out of the export, but still reaches the layers of a subscriber passed to
    ///   [`AppInsights::with_subscriber`], as far as their own filters let it.
    ///
    /// Requests are exported at INFO, so a minimum level above INFO exports no requests, and live metrics shows no request rates.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    /// use tracing_subscriber::filter::LevelFilter;
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_minimum_level(LevelFilter::INFO);
    /// ```
    pub fn with_minimum_level(self, minimum_level: LevelFilter) -> AppInsights<Ready, C, R, U, P, E> {
        AppInsights {
            connection_string: self.connection_string,
            config: self.config,
            client: self.client,
            enable_live_metrics: self.enable_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate: self.sample_rate,
            batch_runtime: self.batch_runtime,
            minimum_level,
            subscriber: self.subscriber,
            should_catch_panic: self.should_catch_panic,
            panic_message: self.panic_message,
            is_noop: self.is_noop,
            field_mapper: self.field_mapper,
            panic_mapper: self.panic_mapper,
            success_filter: self.success_filter,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }

    /// Sets the subscriber to use for telemetry.  The default is a new subscriber.
    ///
    /// This crate adds its layers on top of the subscriber.  The minimum level filters spans for every layer, and events only for
    /// this crate's own: a layer of the subscriber's own gets every event, at every level, unless it has a filter of its own, as
    /// the `fmt` layer below does, but never a span below the minimum level.  A filter that applies to the whole subscriber, such
    /// as a `LevelFilter` or an `EnvFilter` added with `.with(..)`, filters what this crate exports too.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    /// use tracing_subscriber::{filter::LevelFilter, fmt, layer::SubscriberExt, Layer};
    ///
    /// let i = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_subscriber(
    ///         tracing_subscriber::registry().with(fmt::layer().with_filter(LevelFilter::DEBUG)),
    ///     );
    /// ```
    pub fn with_subscriber<T>(self, subscriber: T) -> AppInsights<Ready, C, R, T, P, E> {
        AppInsights {
            connection_string: self.connection_string,
            config: self.config,
            client: self.client,
            enable_live_metrics: self.enable_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate: self.sample_rate,
            batch_runtime: self.batch_runtime,
            minimum_level: self.minimum_level,
            subscriber: Some(subscriber),
            should_catch_panic: self.should_catch_panic,
            panic_message: self.panic_message,
            is_noop: self.is_noop,
            field_mapper: self.field_mapper,
            panic_mapper: self.panic_mapper,
            success_filter: self.success_filter,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }

    /// Sets the runtime to use for the telemetry batch exporter.  The default is Tokio.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    /// use opentelemetry_sdk::runtime::Tokio;
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_runtime(Tokio);
    /// ```
    pub fn with_runtime<T>(self, runtime: T) -> AppInsights<Ready, C, T, U, P, E>
    where
        T: RuntimeChannel,
    {
        AppInsights {
            connection_string: self.connection_string,
            config: self.config,
            client: self.client,
            enable_live_metrics: self.enable_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate: self.sample_rate,
            batch_runtime: runtime,
            minimum_level: self.minimum_level,
            subscriber: self.subscriber,
            should_catch_panic: self.should_catch_panic,
            panic_message: self.panic_message,
            is_noop: self.is_noop,
            field_mapper: self.field_mapper,
            panic_mapper: self.panic_mapper,
            success_filter: self.success_filter,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }

    /// Sets whether or not to catch panics, and emit a trace for them.  The default is false.
    ///
    /// A caught panic is exported as an exception, and answered with a 500 whose JSON body is
    /// `{"status":500,"message":"Internal Server Error"}`.  [`AppInsights::with_panic_mapper`] sets another answer.
    ///
    /// What the exception carries of the panic's message is set by [`AppInsights::with_panic_message`].  By default it carries the
    /// message only when the message is a fixed string built into the program, and `None` for every other panic, such as
    /// `unwrap()` on an `Err`, whose message is built at run time and can carry anything the app had at hand.  The body never
    /// quotes the message.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_catch_panic(true);
    /// ```
    pub fn with_catch_panic(self, should_catch_panic: bool) -> AppInsights<Ready, C, R, U, P, E> {
        AppInsights {
            connection_string: self.connection_string,
            config: self.config,
            client: self.client,
            enable_live_metrics: self.enable_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate: self.sample_rate,
            batch_runtime: self.batch_runtime,
            minimum_level: self.minimum_level,
            subscriber: self.subscriber,
            should_catch_panic,
            panic_message: self.panic_message,
            is_noop: self.is_noop,
            field_mapper: self.field_mapper,
            panic_mapper: self.panic_mapper,
            success_filter: self.success_filter,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }

    /// Sets what a caught panic's exception, and the panic mapper, get of the panic's message, with
    /// [`AppInsights::with_catch_panic`] on.  The default is [`PanicMessage::FixedOnly`], which leaves out every message built at
    /// run time.  [`PanicMessage`] says what each choice sends.
    ///
    /// ```
    /// use axum_insights::{AppInsights, PanicMessage, Ready};
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_catch_panic(true)
    ///     .with_panic_message(PanicMessage::redacted(|message| {
    ///         message.replace("hunter2", "[redacted]")
    ///     }));
    /// ```
    pub fn with_panic_message(self, panic_message: PanicMessage) -> AppInsights<Ready, C, R, U, P, E> {
        AppInsights {
            connection_string: self.connection_string,
            config: self.config,
            client: self.client,
            enable_live_metrics: self.enable_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate: self.sample_rate,
            batch_runtime: self.batch_runtime,
            minimum_level: self.minimum_level,
            subscriber: self.subscriber,
            should_catch_panic: self.should_catch_panic,
            panic_message,
            is_noop: self.is_noop,
            field_mapper: self.field_mapper,
            panic_mapper: self.panic_mapper,
            success_filter: self.success_filter,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }

    /// Sets whether or not to make this telemetry layer a noop.  The default is false.
    ///
    /// This is useful whenever you are running axum tests, as the global subscriber cannot be
    /// set in a multiple times.  Effectively, this causes the telemetry layer to be a no-op.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    ///
    /// let i = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_noop(true);
    /// ```
    pub fn with_noop(self, should_noop: bool) -> AppInsights<Ready, C, R, U, P, E> {
        AppInsights {
            connection_string: self.connection_string,
            config: self.config,
            client: self.client,
            enable_live_metrics: self.enable_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate: self.sample_rate,
            batch_runtime: self.batch_runtime,
            minimum_level: self.minimum_level,
            subscriber: self.subscriber,
            should_catch_panic: self.should_catch_panic,
            panic_message: self.panic_message,
            is_noop: should_noop,
            field_mapper: self.field_mapper,
            panic_mapper: self.panic_mapper,
            success_filter: self.success_filter,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }

    /// Sets a function to extract extra fields from the request.  The default is no extra fields.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    /// use std::collections::HashMap;
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_field_mapper(|parts| {
    ///         let mut map = HashMap::new();
    ///         map.insert("extra_field".to_owned(), "extra_value".to_owned());
    ///         map
    ///     });
    /// ```
    pub fn with_field_mapper<F>(self, field_mapper: F) -> AppInsights<Ready, C, R, U, P, E>
    where
        F: Fn(&http::request::Parts) -> HashMap<String, String> + Send + Sync + 'static,
    {
        AppInsights {
            connection_string: self.connection_string,
            config: self.config,
            client: self.client,
            enable_live_metrics: self.enable_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate: self.sample_rate,
            batch_runtime: self.batch_runtime,
            minimum_level: self.minimum_level,
            subscriber: self.subscriber,
            should_catch_panic: self.should_catch_panic,
            panic_message: self.panic_message,
            is_noop: self.is_noop,
            field_mapper: Some(Arc::new(field_mapper)),
            panic_mapper: self.panic_mapper,
            success_filter: self.success_filter,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }

    /// Sets a function that turns a caught panic's message into the status and the JSON body of the response.  The default answers
    /// 500 with `{"status":500,"message":"Internal Server Error"}`, which never quotes the panic.
    ///
    /// The function gets what the exported exception gets of the panic's message, as [`AppInsights::with_panic_message`] sets it:
    /// by default, `Some("...")` when the message is a fixed string, and `None` for every other panic.  Even a fixed string can
    /// carry something private, so answer with only what the client may see.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    ///
    /// struct WebError {
    ///     message: String,
    /// }
    ///
    /// let i = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_panic_mapper(|_panic| (500, WebError { message: "Unexpected error.".into() }));
    /// ```
    pub fn with_panic_mapper<F, T>(self, panic_mapper: F) -> AppInsights<Ready, C, R, U, T, E>
    where
        F: Fn(String) -> (u16, T) + Send + Sync + 'static,
    {
        AppInsights {
            connection_string: self.connection_string,
            config: self.config,
            client: self.client,
            enable_live_metrics: self.enable_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate: self.sample_rate,
            batch_runtime: self.batch_runtime,
            minimum_level: self.minimum_level,
            subscriber: self.subscriber,
            should_catch_panic: self.should_catch_panic,
            panic_message: self.panic_message,
            is_noop: self.is_noop,
            field_mapper: self.field_mapper,
            panic_mapper: Some(Arc::new(panic_mapper)),
            success_filter: self.success_filter,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }

    /// Sets a function to determine the success-iness of a status.  The default is (100 - 399 => true).
    ///
    /// This allows you to fine-tune which statuses are considered successful, and which are not.  If you have
    /// lots of spurious 404s, for example, you can add that to the success statuses.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    /// use http::StatusCode;
    ///
    /// let i = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_success_filter(|status| {
    ///         status.is_success()
    ///             || status.is_redirection()
    ///             || status.is_informational()
    ///             || status == StatusCode::NOT_FOUND
    ///     });
    /// ```
    pub fn with_success_filter<F>(self, success_filter: F) -> AppInsights<Ready, C, R, U, P, E>
    where
        F: Fn(StatusCode) -> bool + Send + Sync + 'static,
    {
        AppInsights {
            connection_string: self.connection_string,
            config: self.config,
            client: self.client,
            enable_live_metrics: self.enable_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate: self.sample_rate,
            batch_runtime: self.batch_runtime,
            minimum_level: self.minimum_level,
            subscriber: self.subscriber,
            should_catch_panic: self.should_catch_panic,
            panic_message: self.panic_message,
            is_noop: self.is_noop,
            field_mapper: self.field_mapper,
            panic_mapper: self.panic_mapper,
            success_filter: Some(Arc::new(success_filter)),
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }

    /// Sets the function that decides what each request records as `url.full`, the URL Application Insights shows for it.
    /// The default records the full URI, query string included.
    ///
    /// The function gets the request's parts.  The [`url_mapper`] module has three ready-made mappers:
    ///
    /// * [`url_mapper::route_template_or_unmatched`] records the matched route, such as `/invite/{token}`, and a placeholder when
    ///   no route matched, so it never records a path.  Use it when a path can carry a secret.
    /// * [`url_mapper::route_template`] records the matched route, and the path without the query string when no route matched.
    /// * [`url_mapper::path`] records the path without the query string.
    ///
    /// The route is only known once the router has matched the request, so add the layer with [`axum::Router::layer`] after the
    /// routes.
    ///
    /// ```
    /// use axum_insights::{url_mapper, AppInsights, Ready};
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_url_mapper(url_mapper::route_template_or_unmatched);
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_url_mapper(|parts| format!("https://example.com{}", parts.uri.path()));
    /// ```
    pub fn with_url_mapper<F>(self, url_mapper: F) -> AppInsights<Ready, C, R, U, P, E>
    where
        F: Fn(&http::request::Parts) -> String + Send + Sync + 'static,
    {
        AppInsights {
            url_mapper: Some(Arc::new(url_mapper)),
            ..self
        }
    }

    /// Sets the request header that each request's `client.address`, the client IP Application Insights shows for it, is read from.
    /// The default is `x-forwarded-for`.
    ///
    /// The header holds an IP address, or a comma-separated list of them whose first entry is the client, as `x-forwarded-for`
    /// does, and an entry may carry a port.  From the RFC 7239 `forwarded` header, the `for=` parameter of the first element is
    /// read.  Only an IP address is ever recorded: a request without the header, or whose first entry is empty or holds anything
    /// but an IP address, records `unknown`.  Behind a proxy that sets its own header, such as `cf-connecting-ip`, name that
    /// header.  Pass `None` to record no client address at all.
    ///
    /// ```
    /// use axum::http::HeaderName;
    /// use axum_insights::{AppInsights, Ready};
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_client_address_header(HeaderName::from_static("cf-connecting-ip"));
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_client_address_header(None);
    /// ```
    pub fn with_client_address_header(self, client_address_header: impl Into<Option<HeaderName>>) -> AppInsights<Ready, C, R, U, P, E> {
        AppInsights {
            client_address_header: client_address_header.into(),
            ..self
        }
    }

    /// Joins each request to the trace of the caller that sent it, by reading the W3C `traceparent` header, and `tracestate` when
    /// present.  The default is `false`: each request starts a trace of its own.
    ///
    /// When on, and the request carries a valid `traceparent`, the request span's parent is that remote span.  In Application
    /// Insights the request then shares the caller's operation id, and its parent is the caller's dependency, such as the
    /// browser SDK's `fetch`.  A missing or malformed header changes nothing: the request starts a trace of its own.  The header
    /// is only ever the parent link, and nothing else is read from it: the caller's sampled flag is ignored, so a request is
    /// exported whatever the header says, and a client cannot keep its own requests out of the export.  The legacy `Request-Id`
    /// header is not read.
    ///
    /// An app that brings its own sampler through [`AppInsights::with_trace_config`] should know what it sees.  Under
    /// `ParentBased`, a request that carries a valid header is a sampled remote child, whatever flag the header had.  A
    /// `TraceIdRatioBased` sampler at the root decides by a hash of the trace id, which the caller chose.
    ///
    /// Any client can send the header, so turn this on only where a trace id or parent span id chosen by a caller is acceptable.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_trace_context(true);
    /// ```
    pub fn with_trace_context(self, should_use_trace_context: bool) -> AppInsights<Ready, C, R, U, P, E> {
        AppInsights {
            correlation: Correlation {
                trace_context: should_use_trace_context,
                ..self.correlation
            },
            ..self
        }
    }

    /// Records the anonymous user and session ids of the Application Insights JavaScript SDK on each request.  The default is
    /// `false`: no cookie is read.
    ///
    /// When on, the request's `Cookie` headers are read for the SDK's `ai_user` and `ai_session` cookies.  Each value reads
    /// `<id>|<more fields>`, and only the part before the first `|` is used, and only when it is 1 to 64 characters from
    /// `A-Z`, `a-z`, `0-9`, `+`, `/`, `=`, `_` and `-`.  A cookie that is absent or holds anything else is ignored.  The ids are
    /// recorded on the request span as `ai.user.id` and `ai.session.id`, which the exporter turns into the request's
    /// `ai.user.id` and `ai.session.id` tags, so that the request joins the browser's user and session.  No other cookie is
    /// read, and nothing is recorded in `user.id`, the authenticated user, since these ids are random and anonymous.
    ///
    /// ```
    /// use axum_insights::{AppInsights, Ready};
    ///
    /// let i: AppInsights<Ready> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_browser_session(true);
    /// ```
    pub fn with_browser_session(self, should_record_browser_session: bool) -> AppInsights<Ready, C, R, U, P, E> {
        AppInsights {
            correlation: Correlation {
                browser_session: should_record_browser_session,
                ..self.correlation
            },
            ..self
        }
    }

    /// Sets the error type to use for telemetry.  The default is ().
    ///
    /// ```
    /// use axum_insights::{AppInsights, AppInsightsError, Ready};
    ///
    /// struct WebError {
    ///     message: String,
    /// }
    ///
    /// impl AppInsightsError for WebError {
    ///     fn message(&self) -> Option<String> {
    ///         Some(self.message.clone())
    ///     }
    ///
    ///     fn backtrace(&self) -> Option<String> {
    ///         None
    ///     }
    /// }
    ///
    /// let i = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .with_error_type::<WebError>();
    /// ```
    pub fn with_error_type<T>(self) -> AppInsights<Ready, C, R, U, P, T> {
        AppInsights {
            connection_string: self.connection_string,
            config: self.config,
            client: self.client,
            enable_live_metrics: self.enable_live_metrics,
            enable_logs: self.enable_logs,
            enable_metrics: self.enable_metrics,
            shutdown_timeout: self.shutdown_timeout,
            client_address_header: self.client_address_header,
            correlation: self.correlation,
            url_mapper: self.url_mapper,
            sample_rate: self.sample_rate,
            batch_runtime: self.batch_runtime,
            minimum_level: self.minimum_level,
            subscriber: self.subscriber,
            should_catch_panic: self.should_catch_panic,
            panic_message: self.panic_message,
            is_noop: self.is_noop,
            field_mapper: self.field_mapper,
            panic_mapper: self.panic_mapper,
            success_filter: self.success_filter,
            _phantom1: std::marker::PhantomData,
            _phantom2: std::marker::PhantomData,
        }
    }

    /// Builds the telemetry layer, and sets it as the global default.
    ///
    /// ```
    /// use axum_insights::{AppInsights, AppInsightsComplete};
    ///
    /// let i: AppInsightsComplete<_, _> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .build_and_set_global_default()
    ///     .unwrap();
    /// ```
    ///
    /// The global default currently has to be set by this library.  If you want to use other subscribers,
    /// then you need to use [`AppInsights::with_subscriber`] to inject that subscriber, and then
    /// allow this call to set the global default.
    ///
    /// If the process already has a global subscriber, this returns an error and changes nothing else: the global tracer and
    /// meter providers, and the panic hook, are only installed once the subscriber is.
    pub fn build_and_set_global_default(self) -> Result<AppInsightsComplete<P, E>, Box<dyn Error + Send + Sync + 'static>>
    where
        C: HttpClient + 'static,
        R: RuntimeChannel,
        U: tracing_subscriber::layer::SubscriberExt + for<'span> tracing_subscriber::registry::LookupSpan<'span> + Send + Sync + 'static,
    {
        let should_catch_panic = self.should_catch_panic;
        let (dispatch, complete) = self.build()?;

        if let Some(dispatch) = dispatch {
            // Nothing global changes until the subscriber is in.  `tracing` has no way to ask whether the global default is taken
            // (`has_been_set` also counts thread-local defaults), so the pipeline is built first, and let go of if it is refused.
            if let Err(error) = tracing::dispatcher::set_global_default(dispatch) {
                complete.abandon();

                return Err(error.into());
            }

            complete.install_global_providers();

            if should_catch_panic {
                install_panic_hook();
            }
        }

        Ok(complete)
    }

    /// Builds the exporters and the subscriber, without installing the subscriber.
    ///
    /// There is no subscriber when the layer is a noop.
    #[allow(clippy::type_complexity)]
    fn build(self) -> Result<(Option<Dispatch>, AppInsightsComplete<P, E>), Box<dyn Error + Send + Sync + 'static>>
    where
        C: HttpClient + 'static,
        R: RuntimeChannel,
        U: tracing_subscriber::layer::SubscriberExt + for<'span> tracing_subscriber::registry::LookupSpan<'span> + Send + Sync + 'static,
    {
        if self.is_noop {
            return Ok((
                None,
                AppInsightsComplete {
                    is_noop: true,
                    field_mapper: None,
                    panic_mapper: None,
                    panic_message: PanicMessage::FixedOnly,
                    success_filter: None,
                    url_mapper: None,
                    client_address_header: None,
                    correlation: Correlation::default(),
                    tracer_provider: None,
                    logger_provider: None,
                    meter_provider: None,
                    shutdown_timeout: self.shutdown_timeout,
                    _phantom: std::marker::PhantomData,
                },
            ));
        }

        let (tracer_provider, logger_provider, meter_provider) = match self.connection_string {
            Some(connection_string) => {
                let exporter = Exporter::new_from_connection_string(connection_string, SharedClient(Arc::new(self.client)))?.with_sample_rate(self.sample_rate);
                let resource = self.config.resource.clone().into_owned();

                let tracer_provider = build_tracer_provider(&exporter, self.config, &self.batch_runtime, self.enable_live_metrics, self.enable_logs);
                let logger_provider = self.enable_logs.then(|| build_logger_provider(&exporter, resource.clone(), &self.batch_runtime));
                let meter_provider = self.enable_metrics.then(|| build_meter_provider(&exporter, resource, &self.batch_runtime));

                (Some(tracer_provider), logger_provider, meter_provider)
            }
            None => (None, None, None),
        };

        let tracer = tracer_provider
            .as_ref()
            .map(|provider| provider.tracer_with_scope(InstrumentationScope::builder(env!("CARGO_PKG_NAME")).with_version(env!("CARGO_PKG_VERSION")).build()));

        // The two arms build different subscriber types, so each is erased into a `Dispatch`.
        let dispatch = match self.subscriber {
            Some(subscriber) => compose_subscriber(subscriber, tracer, logger_provider.as_ref(), self.minimum_level, self.panic_message.clone()),
            None => compose_subscriber(tracing_subscriber::registry(), tracer, logger_provider.as_ref(), self.minimum_level, self.panic_message.clone()),
        };

        Ok((
            Some(dispatch),
            AppInsightsComplete {
                is_noop: false,
                field_mapper: self.field_mapper,
                panic_mapper: self.panic_mapper,
                panic_message: self.panic_message,
                success_filter: self.success_filter,
                url_mapper: self.url_mapper,
                client_address_header: self.client_address_header,
                correlation: self.correlation,
                tracer_provider,
                logger_provider,
                meter_provider,
                shutdown_timeout: self.shutdown_timeout,
                _phantom: std::marker::PhantomData,
            },
        ))
    }
}

/// Builds the tracer provider that exports spans to Application Insights.
///
/// When logs carry the `tracing` events, spans are exported without their events, so that no event lands twice.
fn build_tracer_provider<C, R>(exporter: &Exporter<SharedClient<C>>, config: Config, runtime: &R, enable_live_metrics: bool, enable_logs: bool) -> SdkTracerProvider
where
    C: HttpClient + 'static,
    R: RuntimeChannel,
{
    // The provider builder has no way to take a whole `Config`, so it is applied field by field.
    let Config {
        sampler,
        id_generator,
        span_limits,
        resource,
        ..
    } = config;

    let mut builder = SdkTracerProvider::builder()
        .with_sampler(sampler)
        .with_id_generator(BoxedIdGenerator(id_generator))
        .with_span_limits(span_limits)
        .with_resource(resource.into_owned());

    let batch = WithOldCodeNames(BatchSpanProcessor::builder(exporter.clone(), runtime.clone()).build());

    builder = if enable_logs {
        builder.with_span_processor(WithoutSpanEvents(batch))
    } else {
        builder.with_span_processor(batch)
    };

    if enable_live_metrics {
        builder = builder.with_span_processor(LiveMetricsSpanProcessor::new(exporter.clone(), runtime.clone()));
    }

    builder.build()
}

/// Builds the logger provider that exports `tracing` events to Application Insights as logs.
fn build_logger_provider<C, R>(exporter: &Exporter<SharedClient<C>>, resource: Resource, runtime: &R) -> SdkLoggerProvider
where
    C: HttpClient + 'static,
    R: RuntimeChannel,
{
    SdkLoggerProvider::builder()
        .with_resource(resource)
        .with_log_processor(BatchLogProcessor::builder(exporter.clone(), runtime.clone()).build())
        .build()
}

/// Builds the meter provider that exports the app's metrics to Application Insights.
fn build_meter_provider<C, R>(exporter: &Exporter<SharedClient<C>>, resource: Resource, runtime: &R) -> SdkMeterProvider
where
    C: HttpClient + 'static,
    R: RuntimeChannel,
{
    SdkMeterProvider::builder()
        .with_resource(resource)
        .with_reader(PeriodicReader::builder(exporter.clone(), runtime.clone()).build())
        .build()
}

/// Stacks the span layer and the logs layer on top of the given subscriber, each with a filter of its own.
///
/// The span layer feeds the trace export and live metrics, and the logs layer feeds the log export.  The minimum level filters
/// events only for these two, so the subscriber's own layers still get every event their own filters let through.  Spans are
/// filtered for every layer, by [`OuterLayer`].
fn compose_subscriber<T>(subscriber: T, tracer: Option<SdkTracer>, logger_provider: Option<&SdkLoggerProvider>, minimum_level: LevelFilter, panic_message: PanicMessage) -> Dispatch
where
    T: Subscriber + for<'span> LookupSpan<'span> + Send + Sync + 'static,
{
    // 0.6 recorded no `target` property on spans, and the tracing-opentelemetry upgrade would add one to every span.
    let spans = tracer.map(|tracer| tracing_opentelemetry::layer().with_tracer(tracer).with_target(false).with_filter(exported(minimum_level)));
    let logs = logger_provider.map(|provider| OpenTelemetryTracingBridge::new(provider).with_filter(exported(minimum_level)));

    Dispatch::new(subscriber.with(spans).with(logs).with(OuterLayer {
        minimum_level,
        panic_message,
        inner_hint: None,
    }))
}

/// The layer this crate puts over the whole subscriber, the app's own layers included.
///
/// It keeps every span below the minimum level from existing, for every layer.  The span layer can't see such a span, so while
/// one was current, `Span::current()`, and any work handed off with it, would lose its request.  Events pass at every level, so
/// the app's own layers still get each one their own filters let through.
///
/// It also carries the build's [`PanicMessage`] for the panic hook, which is one for the whole process, and so finds the build
/// it reports to through the subscriber that is current on the panicking thread.
///
/// The level hint of the stack under it is taken once, in `on_layer`, and `tracing` combines it with the stack's live hint by
/// taking the more verbose of the two.  So a `reload` layer in the app's subscriber that raises its level works, and one that
/// lowers it only leaves more switched on than it needs.  But a reload to a layer with no hint at all, such as a boxed layer
/// with no filter, is not seen: the process keeps the level from when the subscriber was built, and events the new layer
/// wants below it stay switched off.
struct OuterLayer {
    minimum_level: LevelFilter,
    panic_message: PanicMessage,
    /// The level hint of the stack under this layer, which this layer passes on, since it lets every event through.
    inner_hint: Option<LevelFilter>,
}

impl<S: Subscriber> tracing_subscriber::Layer<S> for OuterLayer {
    fn on_layer(&mut self, subscriber: &mut S) {
        self.inner_hint = subscriber.max_level_hint();
    }

    fn enabled(&self, metadata: &Metadata<'_>, _ctx: tracing_subscriber::layer::Context<'_, S>) -> bool {
        !metadata.is_span() || *metadata.level() <= self.minimum_level
    }

    fn max_level_hint(&self) -> Option<LevelFilter> {
        self.inner_hint
    }
}

/// The filter of each exporting layer: the spans and events at or above the minimum level, from outside the export pipeline.
///
/// The level hint lets `tracing` switch off the spans and events below the minimum level outright when no other layer wants them.
fn exported(minimum_level: LevelFilter) -> FilterFn<impl Fn(&Metadata<'_>) -> bool> {
    filter_fn(move |metadata| *metadata.level() <= minimum_level && !is_from_export_pipeline(metadata.target())).with_max_level_hint(minimum_level)
}

/// The crates on the export path, besides the `opentelemetry` ones, that emit `tracing` events, or `log` records that a
/// `tracing-log` bridge turns into events, with the features any crate in the app may turn on.
///
/// This is the `reqwest-client` dependency tree of the exporter, filtered to the crates that log: the HTTP client and its
/// connection pool, HTTP/2 and its framing, TLS and certificate checks, the I/O driver, and the DNS resolver reqwest's
/// `hickory-dns` feature brings in, whose networking moved into `hickory_net` in hickory 0.26.
const EXPORT_PIPELINE_CRATES: &[&str] = &[
    "reqwest",
    "hyper",
    "hyper_util",
    "hyper_rustls",
    "h2",
    "tokio_util",
    "want",
    "rustls",
    "rustls_platform_verifier",
    "mio",
    "hickory_resolver",
    "hickory_proto",
    "hickory_net",
];

/// Whether a span or an event comes from the crates that send the telemetry.
///
/// The exporters run on the app's runtime, where OpenTelemetry cannot suppress their own spans and events.  Exporting those
/// would make every export produce more telemetry to export, so neither the span layer nor the logs layer sees them.
fn is_from_export_pipeline(target: &str) -> bool {
    let krate = target.split("::").next().unwrap_or(target);

    krate.starts_with("opentelemetry") || EXPORT_PIPELINE_CRATES.contains(&krate)
}

/// Exports each span without the events that came from `tracing`.
///
/// With logs on, every `tracing` event is already exported as a log, so exporting it again as a span event would duplicate it.
/// The events stay on the span until it ends, where they still mark the span as failed and feed live metrics.  Events added
/// through the OpenTelemetry API, such as `OpenTelemetrySpanExt::add_event` or `record_error`, are no logs, so they stay.
#[derive(Debug)]
struct WithoutSpanEvents<T>(T);

/// Whether a span event is a `tracing` event, which `tracing-opentelemetry` records with a `level` and a `target` attribute
/// ahead of the event's own fields.
fn came_from_tracing(event: &opentelemetry::trace::Event) -> bool {
    matches!(event.attributes.as_slice(), [level, target, ..] if level.key.as_str() == "level" && target.key.as_str() == "target")
}

impl<T: SpanProcessor> SpanProcessor for WithoutSpanEvents<T> {
    fn on_start(&self, span: &mut opentelemetry_sdk::trace::Span, cx: &opentelemetry::Context) {
        self.0.on_start(span, cx);
    }

    fn on_end(&self, mut span: SpanData) {
        span.events.events.retain(|event| !came_from_tracing(event));
        self.0.on_end(span);
    }

    fn force_flush(&self) -> OTelSdkResult {
        self.0.force_flush()
    }

    fn shutdown_with_timeout(&self, timeout: Duration) -> OTelSdkResult {
        self.0.shutdown_with_timeout(timeout)
    }

    fn set_resource(&mut self, resource: &Resource) {
        self.0.set_resource(resource);
    }
}

/// The names tracing-opentelemetry 0.32 and later give a span's source location, each with the name 0.6 exported it under.
///
/// The appender gives logs the old names too, so with these, every signal names the source location the same way.
const OLD_CODE_NAMES: [(&str, &str); 3] = [("code.file.path", "code.filepath"), ("code.line.number", "code.lineno"), ("code.module.name", "code.namespace")];

/// Exports each span, and each of its events, with the names 0.6 gave their source location, so that queries keyed on those
/// names keep working.
#[derive(Debug)]
struct WithOldCodeNames<T>(T);

/// Renames the source-location attributes to their old names.
fn rename_to_old_code_names(attributes: &mut [KeyValue]) {
    for attribute in attributes {
        if let Some(&(_, old)) = OLD_CODE_NAMES.iter().find(|(new, _)| attribute.key.as_str() == *new) {
            attribute.key = Key::from_static_str(old);
        }
    }
}

impl<T: SpanProcessor> SpanProcessor for WithOldCodeNames<T> {
    fn on_start(&self, span: &mut opentelemetry_sdk::trace::Span, cx: &opentelemetry::Context) {
        self.0.on_start(span, cx);
    }

    fn on_end(&self, mut span: SpanData) {
        rename_to_old_code_names(&mut span.attributes);

        for event in &mut span.events.events {
            rename_to_old_code_names(&mut event.attributes);
        }

        self.0.on_end(span);
    }

    fn force_flush(&self) -> OTelSdkResult {
        self.0.force_flush()
    }

    fn shutdown_with_timeout(&self, timeout: Duration) -> OTelSdkResult {
        self.0.shutdown_with_timeout(timeout)
    }

    fn set_resource(&mut self, resource: &Resource) {
        self.0.set_resource(resource);
    }
}

/// The [`PanicMessage`] of the build whose subscriber is current on this thread.
///
/// A subscriber that is not one of this crate's, or none, gives the default, which sends the least.  The choice is cloned out,
/// so that the app's redactor never runs inside `tracing`'s lookup of the current subscriber.
fn current_panic_message() -> PanicMessage {
    tracing::dispatcher::get_default(|dispatch| dispatch.downcast_ref::<OuterLayer>().map(|layer| layer.panic_message.clone())).unwrap_or_default()
}

/// Installs a panic hook that emits an `exception` event for every panic, then runs the previous hook.
///
/// The event goes to whichever subscriber is current on the panicking thread, so one hook serves every build, and that build's
/// [`PanicMessage`] says what the event carries of the message.  Installing it once per process keeps a second build from
/// reporting each panic twice.
fn install_panic_hook() {
    static INSTALL: Once = Once::new();

    INSTALL.call_once(|| {
        let default_panic = panic::take_hook();

        panic::set_hook(Box::new(move |p| {
            // The build this panic reports to says what of its message to send.
            let payload_string = current_panic_message().describe(p.payload());
            let backtrace = Backtrace::force_capture().to_string();

            tracing::event!(
                name: "exception",
                Level::ERROR,
                ai.customEvent.name = "exception",
                "exception.type" = "PANIC",
                exception.message = payload_string,
                exception.stacktrace = backtrace,
                "exception"
            );

            default_panic(p);
        }));
    });
}

/// Runs every operation at once, waits for them until the timeout runs out, and names the signals that failed or did not finish.
///
/// Each operation runs on its own thread.  The SDK's async-runtime processors block until their export finishes, whatever
/// timeout they are given, so only the caller's own deadline keeps an unreachable endpoint from holding it up.  An operation
/// still running at the deadline is left to finish in the background.  A timeout too long to fit on the clock, such as
/// [`Duration::MAX`], means no limit.
fn run_with_timeout(operations: Vec<ProviderOperation>, timeout: Duration) -> Result<(), Box<dyn Error + Send + Sync + 'static>> {
    let deadline = Instant::now().checked_add(timeout);
    let (sender, receiver) = std::sync::mpsc::channel();
    let mut outcomes: Vec<(&str, Option<Result<(), String>>)> = Vec::with_capacity(operations.len());

    for (index, (signal, operation)) in operations.into_iter().enumerate() {
        let sender = sender.clone();
        let spawned = std::thread::Builder::new().name(format!("axum-insights-{signal}")).spawn(move || {
            let _ = sender.send((index, operation(timeout)));
        });

        outcomes.push((signal, spawned.err().map(|error| Err(format!("could not start a thread: {error}")))));
    }

    drop(sender);

    let mut waiting = outcomes.iter().filter(|(_, outcome)| outcome.is_none()).count();
    let mut panicked = false;

    while waiting > 0 {
        let received = match deadline {
            Some(deadline) => receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())),
            None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };

        match received {
            Ok((index, result)) => {
                outcomes[index].1 = Some(result.map_err(|error| error.to_string()));
                waiting -= 1;
            }
            // Every thread still running stopped without a result, which only a panic does.
            Err(RecvTimeoutError::Disconnected) => {
                panicked = true;
                break;
            }
            Err(RecvTimeoutError::Timeout) => break,
        }
    }

    let failures: Vec<String> = outcomes
        .into_iter()
        .filter_map(|(signal, outcome)| match outcome {
            Some(Ok(())) => None,
            Some(Err(error)) => Some(format!("{signal}: {error}")),
            None if panicked => Some(format!("{signal}: panicked before it finished")),
            None => Some(format!("{signal}: did not finish within {timeout:?}")),
        })
        .collect();

    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; ").into())
    }
}

/// Drops the value on a thread of its own, so that the caller never waits for the drop.
fn drop_in_background<T: Send + 'static>(value: T) {
    let (sender, receiver) = std::sync::mpsc::channel::<T>();

    match std::thread::Builder::new().name("axum-insights-drop".to_owned()).spawn(move || drop(receiver.recv())) {
        Ok(_) => {
            if let Err(std::sync::mpsc::SendError(value)) = sender.send(value) {
                std::mem::forget(value);
            }
        }
        // Without a thread to drop it on, leaking it is the only way not to wait.
        Err(_) => std::mem::forget(value),
    }
}

/// Shares one HTTP client between the exporters of every signal.
///
/// The exporter is only `Clone` when its client is, and a caller's client need not be.
#[derive(Debug)]
struct SharedClient<C>(Arc<C>);

impl<C> Clone for SharedClient<C> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

#[async_trait::async_trait]
impl<C: HttpClient> HttpClient for SharedClient<C> {
    async fn send_bytes(&self, request: Request<axum::body::Bytes>) -> Result<Response<axum::body::Bytes>, Box<dyn Error + Send + Sync>> {
        self.0.send_bytes(request).await
    }
}

/// Adapts the boxed id generator a [`Config`] holds to the provider builder, which only takes a concrete type.
#[derive(Debug)]
struct BoxedIdGenerator(Box<dyn IdGenerator>);

impl IdGenerator for BoxedIdGenerator {
    fn new_trace_id(&self) -> TraceId {
        self.0.new_trace_id()
    }

    fn new_span_id(&self) -> SpanId {
        self.0.new_span_id()
    }
}

impl<P, E> AppInsightsComplete<P, E> {
    /// Creates the telemetry layer.
    ///
    /// ```
    /// use axum::Router;
    /// use axum_insights::{AppInsights, AppInsightsComplete};
    ///
    /// let i: AppInsightsComplete<_, _> = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .build_and_set_global_default()
    ///     .unwrap();
    ///
    /// let layer = i.layer();
    ///
    /// // You likely will not need to specify `Router<()>` in your implementation.  This is just for the example.
    /// let app: Router<()> = Router::new()
    ///     // ...
    ///     .layer(layer);
    /// ```
    pub fn layer(&self) -> AppInsightsLayer<P, E> {
        AppInsightsLayer {
            is_noop: self.is_noop,
            field_mapper: self.field_mapper.clone(),
            panic_mapper: self.panic_mapper.clone(),
            panic_message: self.panic_message.clone(),
            success_filter: self.success_filter.clone(),
            url_mapper: self.url_mapper.clone(),
            client_address_header: self.client_address_header.clone(),
            correlation: self.correlation,
            _phantom: std::marker::PhantomData,
        }
    }

    /// Sends every telemetry item that is waiting in a batch, and keeps exporting afterwards.
    ///
    /// Like [`AppInsightsComplete::shutdown`], it returns once the exporters finish, or once the shutdown timeout runs out, with
    /// an error naming the signals that did not finish in time, and it has to be awaited while the exporters' runtime runs.
    ///
    /// A signal that does not finish in time keeps a thread waiting on its exporter until the exporter answers, so calling this
    /// over and over while Application Insights cannot be reached piles up threads.
    ///
    /// Nothing starts until the future is first polled.  After that, dropping it, such as when `tokio::time::timeout` gives up
    /// on it, doesn't stop the flush: it finishes in the background.
    ///
    /// ```
    /// use axum_insights::AppInsights;
    ///
    /// # #[tokio::main]
    /// # async fn main() {
    /// let i = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .build_and_set_global_default()
    ///     .unwrap();
    ///
    /// i.force_flush().await.unwrap();
    /// # }
    /// ```
    pub fn force_flush(&self) -> impl Future<Output = Result<(), Box<dyn Error + Send + Sync + 'static>>> + Send + 'static {
        self.run_on_every_provider(|provider, _| provider.force_flush(), |provider, _| provider.force_flush(), |provider, _| provider.force_flush())
    }

    /// Sends every telemetry item that is waiting in a batch, then shuts down every provider this library installed.
    ///
    /// Call it once, as the app exits, after the server has stopped taking requests: telemetry recorded afterwards is dropped,
    /// and a second call returns an error.  Without it, whatever is still waiting in a batch when the process exits is lost.
    ///
    /// The exporters run on the runtime the telemetry was built on (see [`AppInsights::with_runtime`]), so await this while that
    /// runtime still runs, such as at the end of `#[tokio::main] async fn main`.  It waits on threads of its own, which leaves the
    /// runtime free to run the exporters, so it works on a current-thread runtime and on a runtime with a single worker too.
    ///
    /// It returns once the exporters finish, or once the shutdown timeout runs out (3 seconds by default, see
    /// [`AppInsights::with_shutdown_timeout`]), whichever comes first, so a stop never waits on an Application Insights that cannot
    /// be reached.  When the time runs out, it returns an error naming the signals that did not finish, and those keep trying in
    /// the background until the process exits.  Once the runtime is gone, it fails at once, with an error saying the exporters'
    /// channels are closed.
    ///
    /// Nothing starts until the future is first polled.  After that, dropping it, such as when `tokio::time::timeout` gives up
    /// on it, doesn't stop the shutdown: it finishes in the background, and a later call returns an error, as any second call
    /// does.
    ///
    /// Don't block a runtime's thread on it, such as with `futures::executor::block_on` inside a current-thread runtime: the
    /// exporters need that thread, so nothing is sent until the timeout runs out.  From synchronous code outside the runtime,
    /// `runtime.block_on(telemetry.shutdown())` works.
    ///
    /// ```
    /// use axum_insights::AppInsights;
    ///
    /// # #[tokio::main(flavor = "current_thread")]
    /// # async fn main() {
    /// let i = AppInsights::default()
    ///     .with_connection_string(None)
    ///     .with_service_config("namespace", "name", "servername")
    ///     .build_and_set_global_default()
    ///     .unwrap();
    ///
    /// // ... serve the app ...
    ///
    /// i.shutdown().await.unwrap();
    /// # }
    /// ```
    pub fn shutdown(&self) -> impl Future<Output = Result<(), Box<dyn Error + Send + Sync + 'static>>> + Send + 'static {
        self.run_on_every_provider(
            SdkTracerProvider::shutdown_with_timeout,
            SdkLoggerProvider::shutdown_with_timeout,
            SdkMeterProvider::shutdown_with_timeout,
        )
    }

    /// Installs the tracer and meter providers as the global ones, once this library's subscriber is the global default.
    fn install_global_providers(&self) {
        if let Some(provider) = &self.tracer_provider {
            opentelemetry::global::set_tracer_provider(provider.clone());
        }

        if let Some(provider) = &self.meter_provider {
            opentelemetry::global::set_meter_provider(provider.clone());
        }
    }

    /// Lets go of the providers of a pipeline that was never installed, without waiting for them to shut down.
    ///
    /// Dropping the last reference to a provider shuts it down, and the async-runtime processors then block until their task
    /// on the runtime answers.  On a current-thread runtime, the caller is that runtime, so the drop would never return.
    fn abandon(self) {
        drop_in_background((self.tracer_provider, self.logger_provider, self.meter_provider));
    }

    /// Runs one operation on every installed provider, within the shutdown timeout.
    ///
    /// The waiting happens on a thread of its own, so the caller's thread, which may be the one that runs the exporters, stays free.
    fn run_on_every_provider(
        &self,
        traces: fn(&SdkTracerProvider, Duration) -> OTelSdkResult,
        logs: fn(&SdkLoggerProvider, Duration) -> OTelSdkResult,
        metrics: fn(&SdkMeterProvider, Duration) -> OTelSdkResult,
    ) -> impl Future<Output = Result<(), Box<dyn Error + Send + Sync + 'static>>> + Send + 'static {
        let mut operations: Vec<ProviderOperation> = Vec::with_capacity(3);

        if let Some(provider) = self.tracer_provider.clone() {
            operations.push(("traces", Box::new(move |timeout| traces(&provider, timeout))));
        }

        if let Some(provider) = self.logger_provider.clone() {
            operations.push(("logs", Box::new(move |timeout| logs(&provider, timeout))));
        }

        if let Some(provider) = self.meter_provider.clone() {
            operations.push(("metrics", Box::new(move |timeout| metrics(&provider, timeout))));
        }

        let timeout = self.shutdown_timeout;

        async move {
            let (sender, receiver) = futures::channel::oneshot::channel();

            std::thread::Builder::new().name("axum-insights-wait".to_owned()).spawn(move || {
                let _ = sender.send(run_with_timeout(operations, timeout));
            })?;

            receiver.await?
        }
    }
}

/// The telemetry layer.
///
/// This layer is created by [`AppInsightsComplete::layer`], and it can be used to instrument your [`axum::Router`].
/// Generally, this type will not be used, other than to pass to [`axum::Router::layer`].
#[derive(Clone)]
pub struct AppInsightsLayer<P, E> {
    is_noop: bool,
    field_mapper: OptionalFieldMapper,
    panic_mapper: OptionalPanicMapper<P>,
    panic_message: PanicMessage,
    success_filter: OptionalSuccessFilter,
    url_mapper: OptionalUrlMapper,
    client_address_header: Option<HeaderName>,
    correlation: Correlation,
    _phantom: std::marker::PhantomData<E>,
}

impl<S, P, E> Layer<S> for AppInsightsLayer<P, E> {
    type Service = AppInsightsMiddleware<S, P, E>;

    fn layer(&self, inner: S) -> Self::Service {
        AppInsightsMiddleware {
            inner,
            is_noop: self.is_noop,
            field_mapper: self.field_mapper.clone(),
            panic_mapper: self.panic_mapper.clone(),
            panic_message: self.panic_message.clone(),
            success_filter: self.success_filter.clone(),
            url_mapper: self.url_mapper.clone(),
            client_address_header: self.client_address_header.clone(),
            correlation: self.correlation,
            _phantom: std::marker::PhantomData,
        }
    }
}

/// The telemetry middleware.
///
/// This middleware is created by [`AppInsightsLayer::layer`], and it can be used to instrument your [`axum::Router`].
/// Generally, this type will not be used at all, is it merely satisfies the requirement that [`Layer::Service`]
/// is a [`Service`].
#[derive(Clone)]
pub struct AppInsightsMiddleware<S, P, E> {
    inner: S,
    is_noop: bool,
    field_mapper: OptionalFieldMapper,
    panic_mapper: OptionalPanicMapper<P>,
    panic_message: PanicMessage,
    success_filter: OptionalSuccessFilter,
    url_mapper: OptionalUrlMapper,
    client_address_header: Option<HeaderName>,
    correlation: Correlation,
    _phantom: std::marker::PhantomData<E>,
}

impl<S, P, E> Service<Request<Body>> for AppInsightsMiddleware<S, P, E>
where
    S: Service<Request<Body>, Response = Response> + Send + 'static,
    S::Future: Send + 'static,
    S::Error: Send + 'static,
    P: Serialize + Send + 'static,
    E: AppInsightsError + Serialize + DeserializeOwned + Default + Send + 'static,
{
    type Error = S::Error;
    type Future = BoxFuture<'static, Result<Self::Response, Self::Error>>;
    type Response = S::Response;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request<Body>) -> Self::Future {
        if self.is_noop {
            return Box::pin(self.inner.call(request));
        }

        // Get all of the basic request information.
        let method = request.method().to_string();
        let client_address = self.client_address_header.as_ref().map(|header| {
            request
                .headers()
                .get(header)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| client_address(header, value))
                .map_or_else(|| "unknown".to_owned(), |address| address.to_string())
        });

        // Spit the request into parts, and extract the url, the route, and any extra fields.
        let (mut parts, body) = request.into_parts();
        let url = self.url_mapper.as_ref().map_or_else(|| parts.uri.to_string(), |f| f(&parts));
        let route = futures::executor::block_on(parts.extract::<MatchedPath>())
            .map(|m| m.as_str().to_owned())
            .unwrap_or_else(|_| "unknown".to_owned());
        let extra_fields = self.field_mapper.as_ref().map(|f| f(&parts)).unwrap_or_default();
        let browser_session = if self.correlation.browser_session {
            BrowserSession::from_headers(&parts.headers)
        } else {
            BrowserSession::default()
        };

        // Put the request back together.
        let request = Request::from_parts(parts, body);
        let remote_parent = self.correlation.trace_context.then(|| remote_parent(request.headers())).flatten();

        // Create the span for the request, and leave empty fields for the response records.
        let span = tracing::info_span!(
            "request",
            otel.kind = "server",
            http.request.method = method.as_str(),
            url.full = url.as_str(),
            client.address = client_address.as_deref(),
            http.route = route.as_str(),
            http.response.status_code = tracing::field::Empty,
            otel.status_code = tracing::field::Empty,
            otel.status_description = tracing::field::Empty,
            ai.user.id = browser_session.user_id.as_deref(),
            ai.session.id = browser_session.session_id.as_deref(),
            extra_fields = serde_json::to_string_pretty(&extra_fields).unwrap_or_default()
        );

        // A failure to link the parent only costs the link, and the request goes on with a trace of its own.
        if let Some(remote_parent) = remote_parent {
            let _ = span.set_parent(remote_parent);
        }

        // Clone the panic mapper so that it can be used in the future.
        let panic_mapper = self.panic_mapper.clone();
        let panic_message = self.panic_message.clone();
        let success_filter = self.success_filter.clone();

        // Kick off the request.
        let future = self.inner.call(request);

        // Create the pinned future that is the essence of this middleware after the response.
        Box::pin(
            async move {
                // Get the response, and catch any panics.
                let response = AssertUnwindSafe(future).catch_unwind().instrument(Span::current()).await;

                let response = match response {
                    Ok(response) => response,
                    Err(e) => {
                        // Use the given mapper, or the default error, which never quotes the panic.  For now, a feature of this library is to "panic handle".
                        // A mapper's status that is no HTTP status, or an error that will not serialize, falls back to the default answer.
                        let (status, error_string) = panic_mapper
                            .as_ref()
                            .and_then(|panic_mapper| {
                                // The mapper gets what the exported exception gets of the panic's message.
                                let payload_string = panic_message.describe(&*e);
                                let (status, error) = panic_mapper(payload_string);

                                Some((StatusCode::from_u16(status).ok()?, serde_json::to_string(&error).ok()?))
                            })
                            .unwrap_or_else(|| (StatusCode::INTERNAL_SERVER_ERROR, DEFAULT_PANIC_BODY.to_owned()));

                        // Build a response for the error in the panic case.
                        let mut response = Response::new(Body::from(error_string));
                        *response.status_mut() = status;
                        response.headers_mut().insert(http::header::CONTENT_TYPE, HeaderValue::from_static("application/json"));

                        Ok(response)
                    }
                }?;

                // Get the response status information, and determine success.
                let status = response.status();

                let is_success = success_filter
                    .as_ref()
                    .map(|f| f(status))
                    .unwrap_or_else(|| status.is_success() || status.is_redirection() || status.is_informational());

                // Get the span information about the response.
                let (response, otel_status, otel_status_description) = if is_success {
                    // The happy path!
                    (response, "OK", format!(r#"{{ "status": {} }}"#, status.as_u16()))
                } else {
                    // Extract the error from the response, so we can get some data for the response part of the span.

                    // Breakup the response into parts.
                    let (parts, body) = response.into_parts();

                    // Get the body bytes.
                    let body_bytes = body.collect().await.unwrap_or_default().to_bytes();

                    // Deserialize the error.
                    let error: E = serde_json::from_slice(&body_bytes).unwrap_or_default();

                    // Get the stringified error.
                    let error_string = serde_json::to_string_pretty(&error).unwrap_or_default();

                    tracing::event!(
                        name: "exception",
                        Level::ERROR,
                        ai.customEvent.name = "exception",
                        "exception.type" = format!("HTTP {}", status.as_u16()),
                        exception.message = error.message().unwrap_or_default(),
                        exception.stacktrace = error.backtrace().unwrap_or_default(),
                        "exception"
                    );

                    // Recreate the body.
                    let body = Body::from(body_bytes);

                    // Recreate the response.
                    let response = Response::from_parts(parts, body);

                    (response, "ERROR", error_string)
                };

                // Finish the span.
                let span = Span::current().entered();

                span.record("http.response.status_code", status.as_u16());
                span.record("otel.status_code", otel_status);

                if otel_status != "OK" {
                    span.record("otel.status_description", otel_status_description);
                }

                Ok(response)
            }
            .instrument(span),
        )
    }
}

/// The remote span context of the request's `traceparent` header, and its `tracestate`, or `None` when there is no valid one.
///
/// Only the link is taken from it: the sampled flag is forced on, so the caller cannot decide whether its request is exported.
fn remote_parent(headers: &HeaderMap) -> Option<opentelemetry::Context> {
    // The propagator's own parser takes ids of any length, and a leading `+`, so check the shape first.
    if !is_traceparent(headers.get("traceparent")?.to_str().ok()?) {
        return None;
    }

    // Extract onto an empty context, so that a request with no valid header never inherits whatever span is current.
    let context = TraceContextPropagator::new().extract_with_context(&opentelemetry::Context::new(), &HeaderExtractor(headers));
    let remote = context.span().span_context().clone();

    remote
        .is_valid()
        .then(|| opentelemetry::Context::new().with_remote_span_context(SpanContext::new(remote.trace_id(), remote.span_id(), TraceFlags::SAMPLED, true, remote.trace_state().clone())))
}

/// Whether the value is `version-trace id-span id-flags`, as 2, 32, 16 and 2 lowercase hex digits, with neither id all zero.
fn is_traceparent(value: &str) -> bool {
    let fields: Vec<&str> = value.split('-').collect();
    let is_hex = |field: &str, len: usize| field.len() == len && field.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));

    // A later version may add fields, which the propagator also tolerates, but version 00 may not.
    matches!(fields.as_slice(), [version, trace_id, span_id, flags, ..]
        if is_hex(version, 2) && is_hex(trace_id, 32) && is_hex(span_id, 16) && is_hex(flags, 2)
            && trace_id.bytes().any(|byte| byte != b'0') && span_id.bytes().any(|byte| byte != b'0'))
}

/// The ids of the Application Insights JavaScript SDK's `ai_user` and `ai_session` cookies.
#[derive(Debug, Default, PartialEq, Eq)]
struct BrowserSession {
    user_id: Option<String>,
    session_id: Option<String>,
}

impl BrowserSession {
    /// The longest id taken from a cookie.
    const MAX_ID_LEN: usize = 64;

    /// Reads the ids from every `Cookie` header, where the first valid cookie of each name wins.
    fn from_headers(headers: &HeaderMap) -> Self {
        let mut session = Self::default();

        // Split on the bytes, so that a cookie of another app that is not ASCII does not hide the ids beside it.
        for cookie in headers.get_all(http::header::COOKIE).iter().flat_map(|value| value.as_bytes().split(|byte| *byte == b';')) {
            let Some(equals) = cookie.iter().position(|byte| *byte == b'=') else {
                continue;
            };
            let (name, value) = (cookie[..equals].trim_ascii(), cookie[equals + 1..].trim_ascii());

            let slot = match name {
                b"ai_user" => &mut session.user_id,
                b"ai_session" => &mut session.session_id,
                _ => continue,
            };

            if slot.is_none() {
                *slot = Self::id(value);
            }
        }

        session
    }

    /// The id in a cookie value, which is the part before the first `|`, if it is a plausible one.
    fn id(value: &[u8]) -> Option<String> {
        let id = value.split(|byte| *byte == b'|').next()?;
        let is_valid = (1..=Self::MAX_ID_LEN).contains(&id.len()) && id.iter().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=' | b'_' | b'-'));

        // Every byte is ASCII, so this is valid UTF-8.
        is_valid.then(|| String::from_utf8_lossy(id).into_owned())
    }
}

/// The body of the 500 a caught panic answers with when no panic mapper is set.
///
/// A fixed string, so its bytes are exactly the ones the docs quote, whatever `serde_json` features the app's dependency tree
/// turns on.  It never quotes the panic, whose message can carry anything, such as a secret or someone's details.  The panic
/// hook still exports the panic, to the app's own Application Insights resource.
const DEFAULT_PANIC_BODY: &str = r#"{"status":500,"message":"Internal Server Error"}"#;

/// Reads the client's IP address from the value of the client address header.
///
/// The first entry of a comma-separated list is the client.  It is an IP address, with or without a port, or, in an RFC 7239
/// `forwarded` header, a `for=` parameter that holds one.  Anything else, such as an empty entry or an obfuscated identifier,
/// gives `None`, so the header never records more than an IP address.
fn client_address(header: &HeaderName, value: &str) -> Option<IpAddr> {
    let first = value.split(',').next()?.trim();

    let address = if header == http::header::FORWARDED {
        first.split(';').find_map(|pair| {
            let (name, value) = pair.split_once('=')?;

            name.trim().eq_ignore_ascii_case("for").then(|| value.trim().trim_matches('"'))
        })?
    } else {
        first
    };

    address
        .parse::<IpAddr>()
        .or_else(|_| address.parse::<SocketAddr>().map(|socket| socket.ip()))
        .ok()
        .or_else(|| address.strip_prefix('[')?.strip_suffix(']')?.parse().ok())
}

// Non-reqwest noop-client.

/// A no-op client for use when neither the `reqwest-client` feature nor the `reqwest-client-no-tls` feature is enabled.
///
/// Usually, this means that the user should have their own client, and they should use the
/// [`AppInsights::with_client`] method to inject it.
#[cfg(not(feature = "reqwest-client-no-tls"))]
#[derive(Debug)]
pub struct NoopClient;

#[cfg(not(feature = "reqwest-client-no-tls"))]
#[async_trait::async_trait]
impl HttpClient for NoopClient {
    async fn send_bytes(&self, _request: Request<axum::body::Bytes>) -> Result<Response<axum::body::Bytes>, Box<dyn Error + Sync + Send>> {
        Ok(Response::new(axum::body::Bytes::new()))
    }
}

// Tests.

#[cfg(test)]
mod tests {
    use std::sync::mpsc::Sender;

    use axum::{response::IntoResponse, routing::get, Router};
    use http::{HeaderValue, StatusCode};
    use serde::Deserialize;
    use tracing::{instrument::WithSubscriber, span, Subscriber};
    use tracing_subscriber::Layer;

    use super::*;

    #[derive(Clone, Default, Serialize, Deserialize)]
    struct WebError {
        status: u16,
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

    impl IntoResponse for WebError {
        fn into_response(self) -> Response {
            let code = StatusCode::from_u16(self.status).unwrap();
            let body = serde_json::to_string(&self).unwrap();

            (code, body).into_response()
        }
    }

    /// Reports what the subscriber sees on the thread that made it.
    ///
    /// `test_integration` puts this layer on the global subscriber, which every thread without a default of its own also reaches,
    /// such as the exporters' threads and other tests' threads.  Their spans and events would land among the ones the test checks,
    /// so the layer leaves them out.  It also ignores a closed channel, because the layer outlives its test.
    struct TestSubscriberLayer {
        sender: Sender<String>,
        thread: std::thread::ThreadId,
    }

    impl TestSubscriberLayer {
        fn new(sender: Sender<String>) -> Self {
            Self {
                sender,
                thread: std::thread::current().id(),
            }
        }

        fn report(&self, message: String) {
            if std::thread::current().id() == self.thread {
                let _ = self.sender.send(message);
            }
        }
    }

    impl<S> Layer<S> for TestSubscriberLayer
    where
        S: Subscriber,
    {
        fn on_new_span(&self, attrs: &span::Attributes<'_>, _id: &span::Id, _ctx: tracing_subscriber::layer::Context<'_, S>) {
            self.report(format!("new|{}", attrs.metadata().name()));
        }

        fn on_event(&self, event: &tracing::Event<'_>, _ctx: tracing_subscriber::layer::Context<'_, S>) {
            self.report(format!("event|{}", event.metadata().name()));
        }

        fn on_record(&self, _id: &span::Id, values: &span::Record<'_>, _ctx: tracing_subscriber::layer::Context<'_, S>) {
            self.report(format!("record|{:?}", values));
        }

        fn on_close(&self, _id: span::Id, _ctx: tracing_subscriber::layer::Context<'_, S>) {
            self.report("close".to_string());
        }
    }

    // A named handler, so the panic has a concrete return type rather than relying on never-type fallback.
    async fn panicking_handler() -> StatusCode {
        panic!("panic")
    }

    #[tokio::test]
    async fn test_integration() {
        let (sender, receiver) = std::sync::mpsc::channel();
        let subscriber = tracing_subscriber::registry().with(TestSubscriberLayer::new(sender.clone()));

        let i = AppInsights::default()
            .with_connection_string(None)
            .with_service_config("namespace", "name", "servername")
            .with_client(reqwest::Client::new())
            .with_sample_rate(1.0)
            .with_minimum_level(LevelFilter::INFO)
            .with_runtime(Tokio)
            .with_catch_panic(true)
            .with_subscriber(subscriber)
            .with_field_mapper(|_| {
                let mut map = HashMap::new();
                map.insert("extra_field".to_owned(), "extra_value".to_owned());
                map
            })
            .with_panic_mapper(|panic| (500, WebError { status: 500, message: panic }))
            .with_success_filter(|status| status.is_success() || status.is_redirection() || status.is_informational() || status == StatusCode::NOT_FOUND)
            .with_error_type::<WebError>()
            .build_and_set_global_default()
            .unwrap();

        let layer = i.layer();

        let mut app: Router<()> = Router::new()
            .route("/succeed1", get(|| async { Response::new(Body::empty()) }))
            .route("/succeed2", get(|| async { (StatusCode::NOT_MODIFIED, "") }))
            .route("/succeed3", get(|| async { (StatusCode::NOT_FOUND, "") }))
            .route("/fail1", get(|| async { WebError { status: 429, message: "foo".to_string() } }))
            .route("/fail2", get(panicking_handler))
            .layer(layer);

        // Regular success.

        let request = Request::builder().uri("/succeed1").body(Body::empty()).unwrap();
        // This is required because there are multiple impls of `ready` for `Router`. 🙄
        let response = <axum::Router as tower::ServiceExt<Request<Body>>>::ready(&mut app).await.unwrap().call(request).await.unwrap();
        assert_eq!(response.status(), 200);

        assert_eq!("new|request", receiver.recv().unwrap());
        assert!(receiver.recv().unwrap().starts_with("record|Record { values: ValueSet { http.response.status_code: 200"));
        assert!(receiver.recv().unwrap().starts_with("record|Record { values: ValueSet { otel.status_code: \"OK\""));
        assert_eq!("close", receiver.recv().unwrap());

        // Redirect success.

        let request = Request::builder().uri("/succeed2").body(Body::empty()).unwrap();
        let response = <axum::Router as tower::ServiceExt<Request<Body>>>::ready(&mut app).await.unwrap().call(request).await.unwrap();
        assert_eq!(response.status(), 304);

        assert_eq!("new|request", receiver.recv().unwrap());
        assert!(receiver.recv().unwrap().starts_with("record|Record { values: ValueSet { http.response.status_code: 304"));
        assert!(receiver.recv().unwrap().starts_with("record|Record { values: ValueSet { otel.status_code: \"OK\""));
        assert_eq!("close", receiver.recv().unwrap());

        // Custom success.

        let request = Request::builder().uri("/succeed3").body(Body::empty()).unwrap();
        let response = <axum::Router as tower::ServiceExt<Request<Body>>>::ready(&mut app).await.unwrap().call(request).await.unwrap();
        assert_eq!(response.status(), 404);

        assert_eq!("new|request", receiver.recv().unwrap());
        assert!(receiver.recv().unwrap().starts_with("record|Record { values: ValueSet { http.response.status_code: 404"));
        assert!(receiver.recv().unwrap().starts_with("record|Record { values: ValueSet { otel.status_code: \"OK\""));
        assert_eq!("close", receiver.recv().unwrap());

        // Failure.

        let request = Request::builder().uri("/fail1").body(Body::empty()).unwrap();
        let response = <axum::Router as tower::ServiceExt<Request<Body>>>::ready(&mut app).await.unwrap().call(request).await.unwrap();
        assert_eq!(response.status(), 429);

        assert_eq!("new|request", receiver.recv().unwrap());
        assert!(receiver.recv().unwrap().starts_with("event|exception"));
        assert!(receiver.recv().unwrap().starts_with("record|Record { values: ValueSet { http.response.status_code: 429"));
        assert!(receiver.recv().unwrap().starts_with("record|Record { values: ValueSet { otel.status_code: \"ERROR\""));
        assert!(receiver
            .recv()
            .unwrap()
            .starts_with("record|Record { values: ValueSet { otel.status_description: \"{\\n  \\\"status\\\": 429,\\n  \\\"message\\\": \\\"foo\\\"\\n}\""));
        assert_eq!("close", receiver.recv().unwrap());

        // Panic.

        let request = Request::builder().uri("/fail2").body(Body::empty()).unwrap();
        let response = <axum::Router as tower::ServiceExt<Request<Body>>>::ready(&mut app).await.unwrap().call(request).await.unwrap();
        assert_eq!(response.status(), 500);

        assert_eq!("new|request", receiver.recv().unwrap());
        assert!(receiver.recv().unwrap().starts_with("event|exception"));
        assert!(receiver.recv().unwrap().starts_with("event|exception"));
        assert!(receiver.recv().unwrap().starts_with("record|Record { values: ValueSet { http.response.status_code: 500"));
        assert!(receiver.recv().unwrap().starts_with("record|Record { values: ValueSet { otel.status_code: \"ERROR\""));
        assert!(receiver
            .recv()
            .unwrap()
            .starts_with("record|Record { values: ValueSet { otel.status_description: \"{\\n  \\\"status\\\": 500,\\n  \\\"message\\\": \\\"Some(\\\\\\\"panic\\\\\\\")\\\"\\n}\""));
        assert_eq!("close", receiver.recv().unwrap());
    }

    #[tokio::test]
    async fn test_noop() {
        let (sender, receiver) = std::sync::mpsc::channel();
        let subscriber = tracing_subscriber::registry().with(TestSubscriberLayer::new(sender.clone()));

        let i = AppInsights::default()
            .with_connection_string(None)
            .with_service_config("namespace", "name", "servername")
            .with_subscriber(subscriber)
            .with_noop(true)
            .build_and_set_global_default()
            .unwrap();

        let layer = i.layer();

        let mut app: Router<()> = Router::new().route("/succeed1", get(|| async { Response::new(Body::empty()) })).layer(layer);

        // Regular success.

        let request = Request::builder().uri("/succeed1").body(Body::empty()).unwrap();
        let response = <axum::Router as tower::ServiceExt<Request<Body>>>::ready(&mut app).await.unwrap().call(request).await.unwrap();
        assert_eq!(response.status(), 200);

        assert!(receiver.try_recv().is_err());
    }

    // Export tests.
    //
    // These build a real exporter whose HTTP client keeps every envelope it is asked to send, then assert on those envelopes.
    // Each test installs its subscriber for its own thread only, so the tests can run side by side.

    const CONNECTION_STRING: &str = "InstrumentationKey=00000000-0000-0000-0000-000000000000;IngestionEndpoint=https://ingest.example.com/;LiveEndpoint=https://live.example.com/";

    /// An HTTP client that keeps the envelopes posted to `/v2/track`, and answers every request with an empty 200.
    #[derive(Clone, Debug, Default)]
    struct CapturingClient {
        envelopes: Arc<std::sync::Mutex<Vec<serde_json::Value>>>,
    }

    impl CapturingClient {
        /// The captured envelopes of one telemetry type, such as `Request` or `Message`.
        fn items(&self, kind: &str) -> Vec<serde_json::Value> {
            let name = format!("Microsoft.ApplicationInsights.{kind}");

            self.envelopes.lock().unwrap().iter().filter(|envelope| envelope["name"] == name.as_str()).cloned().collect()
        }

        /// Every captured envelope, as one JSON string.
        fn raw(&self) -> String {
            serde_json::to_string(&*self.envelopes.lock().unwrap()).unwrap()
        }
    }

    #[async_trait::async_trait]
    impl HttpClient for CapturingClient {
        async fn send_bytes(&self, request: Request<axum::body::Bytes>) -> Result<Response<axum::body::Bytes>, Box<dyn Error + Send + Sync>> {
            if request.uri().path() == "/v2/track" {
                let mut json = Vec::new();
                std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(request.body().as_ref()), &mut json)?;

                let envelopes: Vec<serde_json::Value> = serde_json::from_slice(&json)?;
                self.envelopes.lock().unwrap().extend(envelopes);
            }

            Ok(Response::new(axum::body::Bytes::new()))
        }
    }

    /// The builder every export test starts from: a real exporter that sends to the capturing client.
    fn exporting(client: &CapturingClient) -> AppInsights<Ready, CapturingClient> {
        AppInsights::default()
            .with_connection_string(CONNECTION_STRING.to_owned())
            .with_service_config("namespace", "name", "servername")
            .with_client(client.clone())
    }

    /// Builds the telemetry, and installs its subscriber for the current thread until the guard drops.
    fn install<C, R, U, P, E>(insights: AppInsights<Ready, C, R, U, P, E>) -> (tracing::subscriber::DefaultGuard, AppInsightsComplete<P, E>)
    where
        C: HttpClient + 'static,
        R: RuntimeChannel,
        U: tracing_subscriber::layer::SubscriberExt + for<'span> LookupSpan<'span> + Send + Sync + 'static,
    {
        let should_catch_panic = insights.should_catch_panic;

        // Building the providers emits a few events of its own.  Keep them off the global subscriber that `test_integration` installs.
        let (dispatch, complete) = tracing::subscriber::with_default(tracing::subscriber::NoSubscriber::default(), || insights.build()).unwrap();
        let dispatch = dispatch.unwrap();
        let guard = tracing::dispatcher::set_default(&dispatch);
        complete.install_global_providers();

        // Never drop the subscriber.  While another test registers its own subscriber, `tracing-core` briefly holds a strong
        // reference to every live subscriber under its registry lock.  If this test let go of its subscriber then, the drop would
        // run under that lock, and the providers' drop-time events would try to take the same lock to register their callsites.
        std::mem::forget(dispatch);

        if should_catch_panic {
            install_panic_hook();
        }

        (guard, complete)
    }

    /// Sends one `GET` through the app, and returns the response status.
    async fn get_status(app: &mut Router<()>, uri: &str) -> StatusCode {
        send(app, Request::builder().uri(uri).body(Body::empty()).unwrap()).await
    }

    /// Sends the request through the app, and returns the response status.
    async fn send(app: &mut Router<()>, request: Request<Body>) -> StatusCode {
        respond(app, request).await.status()
    }

    /// Sends the request through the app, and returns the response.
    async fn respond(app: &mut Router<()>, request: Request<Body>) -> Response {
        <axum::Router as tower::ServiceExt<Request<Body>>>::ready(app).await.unwrap().call(request).await.unwrap()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn shutdown_flushes_pending_items() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client));
        let mut app: Router<()> = Router::new().route("/page", get(|| async { "page" })).layer(telemetry.layer());

        assert_eq!(get_status(&mut app, "/page").await, StatusCode::OK);

        // The span batch waits five seconds before it sends on its own, so only the shutdown can have sent this request by now.
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["data"]["baseData"]["name"], "GET /page");
        assert_eq!(requests[0]["tags"]["ai.cloud.role"], "namespace.name");

        // Everything is shut down now, so a second shutdown has nothing left to do.
        assert!(telemetry.shutdown().await.is_err());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn force_flush_sends_pending_items_and_keeps_exporting() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client));
        let mut app: Router<()> = Router::new().route("/page", get(|| async { "page" })).layer(telemetry.layer());

        assert_eq!(get_status(&mut app, "/page").await, StatusCode::OK);
        telemetry.force_flush().await.unwrap();
        assert_eq!(client.items("Request").len(), 1);

        assert_eq!(get_status(&mut app, "/page").await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();
        assert_eq!(client.items("Request").len(), 2);
    }

    /// A handler that opens a span of its own, and logs inside it.
    async fn querying_handler() -> &'static str {
        tracing::info_span!("query").in_scope(|| tracing::info!("querying"));

        "page"
    }

    /// Asserts that the item names its source location as 0.6 did, in the given module of this file.
    fn assert_old_code_names(item: &serde_json::Value, namespace: &str) {
        let properties = &item["data"]["baseData"]["properties"];

        for (new, _) in OLD_CODE_NAMES {
            assert!(properties.get(new).is_none(), "{new}: {properties}");
        }

        assert_eq!(properties["code.filepath"], "src/lib.rs", "{properties}");
        assert_eq!(properties["code.namespace"], namespace, "{properties}");
        assert!(properties["code.lineno"].as_str().is_some_and(|line| line.parse::<u32>().is_ok()), "{properties}");
    }

    /// Asserts that a span records no `target`, which 0.6 left out.
    fn assert_no_target(item: &serde_json::Value) {
        let properties = &item["data"]["baseData"]["properties"];

        assert!(properties.get("target").is_none(), "{properties}");
    }

    /// Asserts that a request, a dependency, and an event inside the dependency all name their source location as 0.6 did.
    async fn assert_every_signal_has_the_old_code_names(should_export_logs: bool) {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_logs(should_export_logs));
        let mut app: Router<()> = Router::new().route("/page", get(querying_handler)).layer(telemetry.layer());

        assert_eq!(get_status(&mut app, "/page").await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);
        assert_old_code_names(&requests[0], "axum_insights");
        assert_no_target(&requests[0]);

        let dependencies = client.items("RemoteDependency");
        assert_eq!(dependencies.len(), 1);
        assert_old_code_names(&dependencies[0], "axum_insights::tests");
        assert_no_target(&dependencies[0]);

        // With logs off, the event rides on its span; with logs on, it is a log.
        let messages = messages_saying(&client, "querying");
        assert_eq!(messages.len(), 1);
        assert_old_code_names(&messages[0], "axum_insights::tests");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn without_logs_a_request_a_dependency_and_a_span_event_have_the_old_code_names() {
        assert_every_signal_has_the_old_code_names(false).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_a_request_a_dependency_and_a_log_have_the_old_code_names() {
        assert_every_signal_has_the_old_code_names(true).await;
    }

    /// The captured messages whose text is `message`.
    fn messages_saying(client: &CapturingClient, message: &str) -> Vec<serde_json::Value> {
        client.items("Message").into_iter().filter(|item| item["data"]["baseData"]["message"] == message).collect()
    }

    /// The captured exceptions whose type is `type_name`.
    fn exceptions_of_type(client: &CapturingClient, type_name: &str) -> Vec<serde_json::Value> {
        client
            .items("Exception")
            .into_iter()
            .filter(|item| item["data"]["baseData"]["exceptions"][0]["typeName"] == type_name)
            .collect()
    }

    /// A handler that logs inside the request span.
    async fn logging_handler() -> &'static str {
        tracing::info!("loading the page");

        "page"
    }

    /// Asserts that a caught panic is exported once as an exception that belongs to its request.
    async fn assert_caught_panic_is_exported_once(should_export_logs: bool) {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_catch_panic(true).with_logs(should_export_logs));
        let mut app: Router<()> = Router::new().route("/boom", get(panicking_handler)).layer(telemetry.layer());

        assert_eq!(get_status(&mut app, "/boom").await, StatusCode::INTERNAL_SERVER_ERROR);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["data"]["baseData"]["success"], false);
        assert_eq!(requests[0]["data"]["baseData"]["responseCode"], "500");

        // The panic hook reports the panic, and the middleware reports the 500 it turned into.
        for type_name in ["PANIC", "HTTP 500"] {
            let exceptions = exceptions_of_type(&client, type_name);
            assert_eq!(exceptions.len(), 1, "{type_name}");
            assert_eq!(exceptions[0]["tags"]["ai.operation.id"], requests[0]["tags"]["ai.operation.id"], "{type_name}");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_caught_panic_is_exported_as_an_exception() {
        assert_caught_panic_is_exported_once(false).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_a_caught_panic_is_exported_as_an_exception() {
        assert_caught_panic_is_exported_once(true).await;
    }

    /// Part of the message `secret_panicking_handler` panics with, standing in for anything private a panic message can carry.
    const PANIC_SECRET: &str = "hunter2";

    /// A handler whose panic message carries something private.
    async fn secret_panicking_handler() -> StatusCode {
        panic!("the session secret is hunter2")
    }

    /// Asks the app for `/boom`, and returns the response's status, content type, and body.
    async fn get_boom(app: &mut Router<()>) -> (StatusCode, Option<HeaderValue>, String) {
        get_with_body(app, "/boom").await
    }

    /// Asks the app for `uri`, and returns the response's status, content type, and body.
    async fn get_with_body(app: &mut Router<()>, uri: &str) -> (StatusCode, Option<HeaderValue>, String) {
        let response = respond(app, Request::builder().uri(uri).body(Body::empty()).unwrap()).await;
        let status = response.status();
        let content_type = response.headers().get(http::header::CONTENT_TYPE).cloned();
        let body = response.into_body().collect().await.unwrap().to_bytes();

        (status, content_type, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn by_default_a_caught_panic_answers_500_in_json_that_never_quotes_the_panic() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_catch_panic(true));
        let mut app: Router<()> = Router::new().route("/boom", get(secret_panicking_handler)).layer(telemetry.layer());

        let (status, content_type, body) = get_boom(&mut app).await;
        telemetry.shutdown().await.unwrap();

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(content_type.as_ref().map(HeaderValue::as_bytes), Some(&b"application/json"[..]));
        assert!(!body.contains(PANIC_SECRET), "the panic's message reached the client: {body}");

        let json: serde_json::Value = serde_json::from_str(&body).unwrap_or_else(|error| panic!("the body is not JSON ({error}): {body}"));
        assert_eq!(json, serde_json::json!({ "status": 500, "message": "Internal Server Error" }));

        // The exact bytes the docs quote, whatever serde_json features the app's dependency tree turns on.
        assert_eq!(body, r#"{"status":500,"message":"Internal Server Error"}"#);
    }

    /// Asserts that a caught panic answered with the default body is still exported with its message.
    async fn assert_caught_panic_is_exported_with_its_message(should_export_logs: bool) {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_catch_panic(true).with_logs(should_export_logs));
        let mut app: Router<()> = Router::new().route("/boom", get(secret_panicking_handler)).layer(telemetry.layer());

        assert_eq!(get_boom(&mut app).await.0, StatusCode::INTERNAL_SERVER_ERROR);
        telemetry.shutdown().await.unwrap();

        let panics = exceptions_of_type(&client, "PANIC");
        assert_eq!(panics.len(), 1);

        let message = panics[0]["data"]["baseData"]["exceptions"][0]["message"].as_str().unwrap_or_default();
        assert!(message.contains(PANIC_SECRET), "{message}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn by_default_a_caught_panic_is_still_exported_with_its_message() {
        assert_caught_panic_is_exported_with_its_message(false).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_a_caught_panic_is_still_exported_with_its_message() {
        assert_caught_panic_is_exported_with_its_message(true).await;
    }

    /// A handler that panics with a message formatted at run time, as `unwrap()` on an `Err` holding user data does.
    async fn formatted_panicking_handler() -> StatusCode {
        let secret = std::hint::black_box(PANIC_SECRET);

        panic!("the session secret is {secret}")
    }

    /// Asserts that a caught panic whose message is built at run time is exported as an exception without that message: a
    /// formatted `panic!`, `expect(..)`, and `unwrap()` on an `Err`.
    ///
    /// By default, only a message that is a fixed string is exported.  One built at run time can carry anything the app had at
    /// hand, so it stays out of telemetry, even when its words are written in the source, as `expect`'s are.
    async fn assert_formatted_panic_is_exported_without_its_message(should_export_logs: bool) {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_catch_panic(true).with_logs(should_export_logs));
        let mut app: Router<()> = Router::new()
            .route("/boom", get(formatted_panicking_handler))
            .route("/expect", get(expecting_handler))
            .route("/unwrap", get(unwrapping_handler))
            .layer(telemetry.layer());

        for uri in ["/boom", "/expect", "/unwrap"] {
            let (status, _, body) = get_with_body(&mut app, uri).await;

            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
            assert!(!body.contains(PANIC_SECRET), "the panic's message reached the client: {body}");
        }

        telemetry.shutdown().await.unwrap();

        assert_eq!(panic_messages(&client), ["None", "None", "None"]);
        assert_never_sent(&client, &[PANIC_SECRET, "the cache is empty"]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_caught_panic_with_a_formatted_message_is_exported_without_it() {
        assert_formatted_panic_is_exported_without_its_message(false).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_a_caught_panic_with_a_formatted_message_is_exported_without_it() {
        assert_formatted_panic_is_exported_without_its_message(true).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_an_error_type_a_caught_panic_exports_its_500_with_the_default_message() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_catch_panic(true).with_error_type::<WebError>());
        let mut app: Router<()> = Router::new().route("/boom", get(secret_panicking_handler)).layer(telemetry.layer());

        assert_eq!(get_boom(&mut app).await.0, StatusCode::INTERNAL_SERVER_ERROR);
        telemetry.shutdown().await.unwrap();

        // The error type now parses the default body, so the 500 carries its message, and only the panic carries the panic's.
        let errors = exceptions_of_type(&client, "HTTP 500");
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0]["data"]["baseData"]["exceptions"][0]["message"], "Internal Server Error");

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);

        for item in [&errors[0], &requests[0]] {
            assert!(!item.to_string().contains(PANIC_SECRET), "{item}");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_panic_mapper_still_sets_the_answer_to_a_caught_panic() {
        let client = CapturingClient::default();
        let insights = exporting(&client).with_catch_panic(true).with_panic_mapper(|panic| (503, WebError { status: 503, message: panic }));
        let (_guard, telemetry) = install(insights);
        let mut app: Router<()> = Router::new().route("/boom", get(secret_panicking_handler)).layer(telemetry.layer());

        let (status, content_type, body) = get_boom(&mut app).await;
        telemetry.shutdown().await.unwrap();

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(content_type.as_ref().map(HeaderValue::as_bytes), Some(&b"application/json"[..]));

        // The mapper still gets the panic's message, and what it returns is the body.
        let error: WebError = serde_json::from_str(&body).unwrap_or_else(|error| panic!("the body is not the mapper's ({error}): {body}"));
        assert_eq!(error.status, 503);
        assert!(error.message.contains(PANIC_SECRET), "{body}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_mapper_that_quotes_a_formatted_panic_still_exports_none_of_it() {
        let client = CapturingClient::default();
        let insights = exporting(&client)
            .with_catch_panic(true)
            .with_error_type::<WebError>()
            .with_panic_mapper(|panic| (500, WebError { status: 500, message: panic }));
        let (_guard, telemetry) = install(insights);
        let mut app: Router<()> = Router::new().route("/boom", get(formatted_panicking_handler)).layer(telemetry.layer());

        let (status, _, body) = get_boom(&mut app).await;
        telemetry.shutdown().await.unwrap();

        // The mapper gets what the exception gets, and the 500 exports the mapper's body, so the formatted text reaches neither.
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(!body.contains(PANIC_SECRET), "the panic's message reached the client: {body}");
        assert_eq!(exceptions_of_type(&client, "PANIC").len(), 1);
        assert_never_sent(&client, &[PANIC_SECRET]);
    }

    /// A handler that panics through `expect(..)`, whose message is written in the source but is still built at run time.
    async fn expecting_handler() -> StatusCode {
        std::hint::black_box(None::<u8>).expect("the cache is empty");

        StatusCode::OK
    }

    /// A handler that panics through `unwrap()` on an `Err` holding the secret.
    async fn unwrapping_handler() -> StatusCode {
        let result: Result<u8, String> = Err(format!("the session secret is {PANIC_SECRET}"));
        std::hint::black_box(result).unwrap();

        StatusCode::OK
    }

    /// The messages of the captured `PANIC` exceptions.
    fn panic_messages(client: &CapturingClient) -> Vec<String> {
        exceptions_of_type(client, "PANIC")
            .iter()
            .map(|exception| exception["data"]["baseData"]["exceptions"][0]["message"].as_str().unwrap_or_default().to_owned())
            .collect()
    }

    /// Asserts that with the full message on, a caught panic is exported with its message, however the panic built it, and that
    /// the body still quotes none of it.
    async fn assert_full_message_is_exported(should_export_logs: bool) {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_catch_panic(true).with_logs(should_export_logs).with_panic_message(PanicMessage::Full));
        let mut app: Router<()> = Router::new()
            .route("/format", get(formatted_panicking_handler))
            .route("/expect", get(expecting_handler))
            .route("/unwrap", get(unwrapping_handler))
            .layer(telemetry.layer());

        for uri in ["/format", "/expect", "/unwrap"] {
            let (status, _, body) = get_with_body(&mut app, uri).await;

            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
            assert_eq!(body, DEFAULT_PANIC_BODY, "the body of {uri} is not the default");
        }

        telemetry.shutdown().await.unwrap();

        let messages = panic_messages(&client);
        assert_eq!(messages.len(), 3, "{messages:?}");

        for expected in [
            "the session secret is hunter2",
            "the cache is empty",
            "called `Result::unwrap()` on an `Err` value: \"the session secret is hunter2\"",
        ] {
            assert!(messages.iter().any(|message| message == expected), "no exception says `{expected}`: {messages:?}");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_the_full_message_a_caught_panic_is_exported_with_it() {
        assert_full_message_is_exported(false).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_and_the_full_message_a_caught_panic_is_exported_with_it() {
        assert_full_message_is_exported(true).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_the_full_message_the_panic_mapper_gets_it() {
        let client = CapturingClient::default();
        let insights = exporting(&client)
            .with_catch_panic(true)
            .with_panic_message(PanicMessage::Full)
            .with_panic_mapper(|panic| (500, WebError { status: 500, message: panic }));
        let (_guard, telemetry) = install(insights);
        let mut app: Router<()> = Router::new().route("/boom", get(formatted_panicking_handler)).layer(telemetry.layer());

        let (_, _, body) = get_boom(&mut app).await;
        telemetry.shutdown().await.unwrap();

        let error: WebError = serde_json::from_str(&body).unwrap_or_else(|error| panic!("the body is not the mapper's ({error}): {body}"));
        assert_eq!(error.message, "the session secret is hunter2");
    }

    /// Asserts that with a redacted message, the redaction, and never the raw message, is what the exception and the logs send,
    /// and what the panic mapper gets.
    async fn assert_only_the_redaction_leaves(should_export_logs: bool) {
        let client = CapturingClient::default();
        let insights = exporting(&client)
            .with_catch_panic(true)
            .with_logs(should_export_logs)
            .with_error_type::<WebError>()
            .with_panic_message(PanicMessage::redacted(|message| message.replace(PANIC_SECRET, "[redacted]")))
            .with_panic_mapper(|panic| (500, WebError { status: 500, message: panic }));
        let (_guard, telemetry) = install(insights);
        let mut app: Router<()> = Router::new().route("/boom", get(formatted_panicking_handler)).layer(telemetry.layer());

        let (status, _, body) = get_boom(&mut app).await;
        telemetry.shutdown().await.unwrap();

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        let error: WebError = serde_json::from_str(&body).unwrap_or_else(|error| panic!("the body is not the mapper's ({error}): {body}"));
        assert_eq!(error.message, "the session secret is [redacted]");

        assert_eq!(panic_messages(&client), ["the session secret is [redacted]"]);
        assert_never_sent(&client, &[PANIC_SECRET]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_a_redacted_message_only_the_redaction_leaves() {
        assert_only_the_redaction_leaves(false).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_and_a_redacted_message_only_the_redaction_leaves() {
        assert_only_the_redaction_leaves(true).await;
    }

    /// Asks a build for `/boom`, which panics with a formatted message, and returns what that build exported.
    async fn panic_in_a_build_of_its_own(panic_message: PanicMessage) -> CapturingClient {
        let client = CapturingClient::default();
        let (guard, telemetry) = install(exporting(&client).with_catch_panic(true).with_panic_message(panic_message));
        let mut app: Router<()> = Router::new().route("/boom", get(formatted_panicking_handler)).layer(telemetry.layer());

        assert_eq!(get_boom(&mut app).await.0, StatusCode::INTERNAL_SERVER_ERROR);
        telemetry.shutdown().await.unwrap();
        drop(guard);

        client
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_one_panic_hook_sends_what_each_build_chose() {
        // The hook is one for the whole process, so each panic has to find the build it reports to, in either order.
        let full = panic_in_a_build_of_its_own(PanicMessage::Full).await;
        let fixed_only = panic_in_a_build_of_its_own(PanicMessage::FixedOnly).await;
        let full_again = panic_in_a_build_of_its_own(PanicMessage::Full).await;

        assert_eq!(panic_messages(&full), ["the session secret is hunter2"]);
        assert_eq!(panic_messages(&fixed_only), ["None"]);
        assert_never_sent(&fixed_only, &[PANIC_SECRET]);
        assert_eq!(panic_messages(&full_again), ["the session secret is hunter2"]);
    }

    /// Asserts that an event inside a request is exported once, and belongs to that request.
    async fn assert_in_span_event_is_exported_once(should_export_logs: bool) {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_logs(should_export_logs));
        let mut app: Router<()> = Router::new().route("/page", get(logging_handler)).layer(telemetry.layer());

        assert_eq!(get_status(&mut app, "/page").await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);

        let messages = messages_saying(&client, "loading the page");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["tags"]["ai.operation.id"], requests[0]["tags"]["ai.operation.id"]);
        assert_eq!(messages[0]["tags"]["ai.operation.parentId"], requests[0]["data"]["baseData"]["id"]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_an_in_span_event_is_exported_once_with_its_operation_id() {
        assert_in_span_event_is_exported_once(true).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn without_logs_an_in_span_event_is_exported_once_with_its_span() {
        assert_in_span_event_is_exported_once(false).await;
    }

    /// A handler that adds events to its span through the OpenTelemetry API, rather than through `tracing`.
    async fn otel_api_handler() -> &'static str {
        use opentelemetry::trace::TraceContextExt;
        use tracing_opentelemetry::OpenTelemetrySpanExt;

        let span = Span::current();
        span.add_event("cache refreshed", vec![KeyValue::new("entries", 3)]);
        span.add_event(
            "exception",
            vec![KeyValue::new("exception.type", "CacheError"), KeyValue::new("exception.message", "the cache is down")],
        );
        span.context().span().record_error(&std::io::Error::other("the disk is full"));
        tracing::info!("loading the page");

        "page"
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_span_events_from_the_opentelemetry_api_are_still_exported() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_logs(true));
        let mut app: Router<()> = Router::new().route("/page", get(otel_api_handler)).layer(telemetry.layer());

        assert_eq!(get_status(&mut app, "/page").await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);
        let operation_id = &requests[0]["tags"]["ai.operation.id"];

        let refreshed = messages_saying(&client, "cache refreshed");
        assert_eq!(refreshed.len(), 1);
        assert_eq!(&refreshed[0]["tags"]["ai.operation.id"], operation_id);

        let exceptions = exceptions_of_type(&client, "CacheError");
        assert_eq!(exceptions.len(), 1);
        assert_eq!(exceptions[0]["data"]["baseData"]["exceptions"][0]["message"], "the cache is down");

        let recorded: Vec<_> = client
            .items("Exception")
            .into_iter()
            .filter(|item| item["data"]["baseData"]["exceptions"][0]["message"] == "the disk is full")
            .collect();
        assert_eq!(recorded.len(), 1);
        assert_eq!(&recorded[0]["tags"]["ai.operation.id"], operation_id);

        // The `tracing` event is still exported once, as a log.
        assert_eq!(messages_saying(&client, "loading the page").len(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_an_in_span_log_carries_its_code_location() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_logs(true));
        let mut app: Router<()> = Router::new().route("/page", get(logging_handler)).layer(telemetry.layer());

        assert_eq!(get_status(&mut app, "/page").await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        let messages = messages_saying(&client, "loading the page");
        assert_eq!(messages.len(), 1);

        let properties = &messages[0]["data"]["baseData"]["properties"];
        assert_eq!(properties["code.namespace"], "axum_insights::tests");
        assert_eq!(properties["code.filepath"], "src/lib.rs");
        assert_eq!(properties["code.filename"], "lib.rs");
        assert!(properties["code.lineno"].as_str().is_some_and(|line| line.parse::<u32>().is_ok()), "{properties}");
    }

    /// An HTTP client that answers like a Live Metrics view someone has open, and reports the exception rate of each live metrics post.
    #[derive(Clone, Debug)]
    struct LiveMetricsClient {
        exception_rates: Sender<f64>,
    }

    #[async_trait::async_trait]
    impl HttpClient for LiveMetricsClient {
        async fn send_bytes(&self, request: Request<axum::body::Bytes>) -> Result<Response<axum::body::Bytes>, Box<dyn Error + Send + Sync>> {
            if request.uri().path().ends_with("QuickPulseService.svc/post") {
                let mut json = Vec::new();
                std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(request.body().as_ref()), &mut json)?;

                let posts: Vec<serde_json::Value> = serde_json::from_slice(&json)?;
                let rates = posts.iter().flat_map(|post| post["Metrics"].as_array().cloned().unwrap_or_default());

                for metric in rates.filter(|metric| metric["Name"] == "\\ApplicationInsights\\Exceptions/Sec") {
                    let _ = self.exception_rates.send(metric["Value"].as_f64().unwrap_or_default());
                }
            }

            Ok(Response::builder().header("x-ms-qps-subscribed", "true").body(axum::body::Bytes::new())?)
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_live_metrics_still_counts_exceptions() {
        let (sender, exception_rates) = std::sync::mpsc::channel();
        let insights = AppInsights::default()
            .with_connection_string(CONNECTION_STRING.to_owned())
            .with_service_config("namespace", "name", "servername")
            .with_client(LiveMetricsClient { exception_rates: sender })
            .with_live_metrics(true)
            .with_logs(true)
            .with_catch_panic(true);
        let (_guard, telemetry) = install(insights);
        let mut app: Router<()> = Router::new().route("/boom", get(panicking_handler)).layer(telemetry.layer());

        // Live metrics only counts once someone opens the view, which it learns from a ping, sent every 5 seconds.  It then posts every
        // second, so the first post means it is counting.
        exception_rates.recv_timeout(Duration::from_secs(30)).expect("live metrics never posted");

        assert_eq!(get_status(&mut app, "/boom").await, StatusCode::INTERNAL_SERVER_ERROR);

        let deadline = Instant::now() + Duration::from_secs(30);
        let counted = std::iter::from_fn(|| exception_rates.recv_timeout(deadline.saturating_duration_since(Instant::now())).ok()).any(|rate| rate > 0.0);

        assert!(counted, "live metrics never counted the exceptions");
        telemetry.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_an_event_outside_any_span_is_exported_as_a_log() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_logs(true));

        tracing::warn!(job = "cleanup", "background job finished");
        telemetry.shutdown().await.unwrap();

        let messages = messages_saying(&client, "background job finished");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["data"]["baseData"]["severityLevel"], 2);
        assert_eq!(messages[0]["data"]["baseData"]["properties"]["job"], "cleanup");
        assert_eq!(messages[0]["tags"]["ai.cloud.role"], "namespace.name");
        assert!(messages[0]["tags"].get("ai.operation.id").is_none());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn without_logs_an_event_outside_any_span_is_not_exported() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client));

        tracing::warn!(job = "cleanup", "background job finished");
        telemetry.shutdown().await.unwrap();

        assert!(messages_saying(&client, "background job finished").is_empty());
    }

    /// Runs `emit` under telemetry with an INFO minimum level, built on an app subscriber whose own layer has no filter, and
    /// returns what that layer saw.
    async fn emit_beside_an_app_layer(client: &CapturingClient, should_export_logs: bool, emit: impl FnOnce()) -> Vec<String> {
        let (sender, receiver) = std::sync::mpsc::channel();
        let app_subscriber = tracing_subscriber::registry().with(TestSubscriberLayer::new(sender));
        let insights = exporting(client).with_logs(should_export_logs).with_minimum_level(LevelFilter::INFO).with_subscriber(app_subscriber);
        let (_guard, telemetry) = install(insights);

        emit();
        telemetry.shutdown().await.unwrap();

        receiver.try_iter().collect()
    }

    /// Asserts that a DEBUG event, below the minimum level, reaches the app's own layer but is not exported, and that a DEBUG span
    /// reaches no layer at all.
    async fn assert_debug_reaches_only_the_app_layer(should_export_logs: bool) {
        let client = CapturingClient::default();
        let seen = emit_beside_an_app_layer(&client, should_export_logs, || {
            tracing::debug_span!("debug span").in_scope(|| tracing::debug!(name: "debug event", "below the minimum level"));
        })
        .await;

        assert!(seen.iter().any(|message| message == "event|debug event"), "the app layer never saw the DEBUG event: {seen:?}");

        // A span below the minimum level never exists, so `Span::current()` is always a span the export can see.
        assert!(!seen.iter().any(|message| message == "new|debug span"), "the DEBUG span exists: {seen:?}");

        assert!(client.items("RemoteDependency").is_empty(), "{}", client.raw());
        assert!(messages_saying(&client, "below the minimum level").is_empty(), "{}", client.raw());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_a_debug_event_below_the_minimum_level_reaches_the_app_layer_but_is_not_exported() {
        assert_debug_reaches_only_the_app_layer(true).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn without_logs_a_debug_event_below_the_minimum_level_reaches_the_app_layer_but_is_not_exported() {
        assert_debug_reaches_only_the_app_layer(false).await;
    }

    /// Asserts that an INFO span and event, at the minimum level, reach the app's own layer and are exported.
    async fn assert_info_reaches_the_app_layer_and_the_export(should_export_logs: bool) {
        let client = CapturingClient::default();
        let seen = emit_beside_an_app_layer(&client, should_export_logs, || {
            tracing::info_span!("info span").in_scope(|| tracing::info!(name: "info event", "at the minimum level"));
        })
        .await;

        for expected in ["new|info span", "event|info event"] {
            assert!(seen.iter().any(|message| message == expected), "the app layer never saw `{expected}`: {seen:?}");
        }

        let dependencies = client.items("RemoteDependency");
        assert_eq!(dependencies.len(), 1, "{dependencies:?}");
        assert_eq!(dependencies[0]["data"]["baseData"]["name"], "info span");
        assert_eq!(messages_saying(&client, "at the minimum level").len(), 1, "{}", client.raw());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_an_info_event_reaches_the_app_layer_and_the_export() {
        assert_info_reaches_the_app_layer_and_the_export(true).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn without_logs_an_info_event_reaches_the_app_layer_and_the_export() {
        assert_info_reaches_the_app_layer_and_the_export(false).await;
    }

    /// Hands work off to a task of its own from inside a DEBUG span, as a handler under `#[instrument(level = "debug")]` or
    /// tower-http's `TraceLayer` does, and logs and opens a span in that work.
    async fn handing_off_handler() -> &'static str {
        async {
            let work = async {
                tracing::info!("handed-off work");
                tracing::info_span!("handed-off span").in_scope(|| {});
            };

            // The test's subscriber is this thread's default, not the global one, so the task carries it along.
            tokio::spawn(work.instrument(Span::current()).with_current_subscriber()).await.unwrap();
        }
        .instrument(tracing::debug_span!("debug step"))
        .await;

        "page"
    }

    /// Asserts that work handed off from inside a DEBUG span keeps its request's operation id while a layer of the app's own
    /// wants DEBUG.
    async fn assert_handed_off_work_keeps_its_request(should_export_logs: bool) {
        let client = CapturingClient::default();
        let app_subscriber = tracing_subscriber::registry().with(TestSubscriberLayer::new(std::sync::mpsc::channel().0));
        let insights = exporting(&client).with_logs(should_export_logs).with_minimum_level(LevelFilter::INFO).with_subscriber(app_subscriber);
        let (_guard, telemetry) = install(insights);
        let mut app: Router<()> = Router::new().route("/page", get(handing_off_handler)).layer(telemetry.layer());

        assert_eq!(get_status(&mut app, "/page").await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);
        let operation_id = &requests[0]["tags"]["ai.operation.id"];

        let messages = messages_saying(&client, "handed-off work");
        assert_eq!(messages.len(), 1, "{}", client.raw());
        assert_eq!(&messages[0]["tags"]["ai.operation.id"], operation_id, "{}", client.raw());

        let spans: Vec<_> = client
            .items("RemoteDependency")
            .into_iter()
            .filter(|item| item["data"]["baseData"]["name"] == "handed-off span")
            .collect();
        assert_eq!(spans.len(), 1, "{}", client.raw());
        assert_eq!(&spans[0]["tags"]["ai.operation.id"], operation_id, "{}", client.raw());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_work_handed_off_from_a_debug_span_keeps_its_request() {
        assert_handed_off_work_keeps_its_request(true).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn without_logs_work_handed_off_from_a_debug_span_keeps_its_request() {
        assert_handed_off_work_keeps_its_request(false).await;
    }

    /// Sets an attribute on the current span from inside a DEBUG span.
    async fn attributing_handler() -> &'static str {
        use tracing_opentelemetry::OpenTelemetrySpanExt;

        tracing::debug_span!("debug step").in_scope(|| Span::current().set_attribute("session.kind", "returning"));

        "page"
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_attribute_set_on_the_current_span_inside_a_debug_span_reaches_the_request() {
        let client = CapturingClient::default();
        let app_subscriber = tracing_subscriber::registry().with(TestSubscriberLayer::new(std::sync::mpsc::channel().0));
        let (_guard, telemetry) = install(exporting(&client).with_minimum_level(LevelFilter::INFO).with_subscriber(app_subscriber));
        let mut app: Router<()> = Router::new().route("/page", get(attributing_handler)).layer(telemetry.layer());

        assert_eq!(get_status(&mut app, "/page").await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["data"]["baseData"]["properties"]["session.kind"], "returning", "{}", client.raw());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_filter_on_the_whole_app_subscriber_filters_the_export_too() {
        let client = CapturingClient::default();
        let app_subscriber = tracing_subscriber::registry().with(LevelFilter::WARN);
        let (_guard, telemetry) = install(exporting(&client).with_logs(true).with_minimum_level(LevelFilter::INFO).with_subscriber(app_subscriber));

        tracing::info!("below the app's own level");
        tracing::warn!("at the app's own level");
        telemetry.shutdown().await.unwrap();

        assert!(messages_saying(&client, "below the app's own level").is_empty(), "{}", client.raw());
        assert_eq!(messages_saying(&client, "at the app's own level").len(), 1, "{}", client.raw());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_events_from_the_export_pipeline_are_not_exported() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_logs(true));

        // One event from each crate on the export path that logs, as those crates name their targets.
        macro_rules! warn_from {
            ($($target:literal),+) => {
                $(tracing::warn!(target: $target, "pipeline warning");)+
            };
        }

        warn_from!(
            "opentelemetry",
            "opentelemetry_sdk",
            "opentelemetry-http",
            "opentelemetry-application-insights",
            "reqwest::connect",
            "hyper::proto::h1::io",
            "hyper_util::client::legacy::pool",
            "hyper_rustls::connector",
            "h2::codec::framed_read",
            "tokio_util::codec::framed_impl",
            "want",
            "rustls::client::hs",
            "rustls_platform_verifier::verification",
            "mio::poll",
            "hickory_resolver::name_server",
            "hickory_proto::xfer",
            "hickory_net::udp::udp_client_stream"
        );

        // Crates whose names only look like those, and the app's own modules named after them, still log.
        tracing::warn!(target: "hyperactive", "app warning");
        tracing::warn!(target: "wanted::list", "app warning");
        tracing::warn!(target: "app::rustls", "app warning");
        telemetry.shutdown().await.unwrap();

        assert!(messages_saying(&client, "pipeline warning").is_empty());
        assert_eq!(messages_saying(&client, "app warning").len(), 3);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn spans_from_the_export_pipeline_are_not_exported() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client));

        // One span from each crate on the export path that opens spans, such as h2 around each frame it writes.
        macro_rules! span_from {
            ($($target:literal),+) => {
                $(tracing::info_span!(target: $target, "pipeline span").in_scope(|| tracing::info!("inside a pipeline span"));)+
            };
        }

        span_from!(
            "opentelemetry_sdk",
            "reqwest::connect",
            "hyper_util::client::legacy::pool",
            "h2::proto::connection",
            "hickory_resolver::lookup",
            "hickory_net::xfer"
        );

        tracing::info_span!(target: "hyperactive", "app span").in_scope(|| {});
        telemetry.shutdown().await.unwrap();

        let dependencies = client.items("RemoteDependency");
        assert_eq!(dependencies.len(), 1, "{dependencies:?}");
        assert_eq!(dependencies[0]["data"]["baseData"]["name"], "app span");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_logs_log_records_from_the_export_pipeline_are_not_exported() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_logs(true));

        // `rustls` and `want` log through the `log` crate, which an app's `tracing-log` bridge turns into `tracing` events.
        for target in [
            "rustls::client::hs",
            "rustls::conn",
            "want",
            "hyper_rustls::connector",
            "rustls_platform_verifier::verification",
            "mio::poll",
        ] {
            tracing_log::format_trace(&log::Record::builder().target(target).level(log::Level::Warn).args(format_args!("pipeline record")).build()).unwrap();
        }

        tracing_log::format_trace(&log::Record::builder().target("app::jobs").level(log::Level::Warn).args(format_args!("app record")).build()).unwrap();
        telemetry.shutdown().await.unwrap();

        assert!(messages_saying(&client, "pipeline record").is_empty());
        assert_eq!(messages_saying(&client, "app record").len(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_404_below_the_success_cutoff_is_not_an_error() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_success_filter(|status| status.as_u16() < 500));
        let mut app: Router<()> = Router::new().route("/gone", get(|| async { StatusCode::NOT_FOUND })).layer(telemetry.layer());

        // One 404 from a handler, and one from the router's fallback.
        assert_eq!(get_status(&mut app, "/gone").await, StatusCode::NOT_FOUND);
        assert_eq!(get_status(&mut app, "/nowhere").await, StatusCode::NOT_FOUND);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 2);

        for request in &requests {
            assert_eq!(request["data"]["baseData"]["success"], true);
            assert_eq!(request["data"]["baseData"]["responseCode"], "404");
        }

        assert!(client.items("Exception").is_empty());
    }

    #[test]
    fn without_a_subscriber_of_this_crates_a_panic_sends_only_a_fixed_message() {
        let under_no_subscriber = tracing::subscriber::with_default(tracing::subscriber::NoSubscriber::default(), current_panic_message);
        let under_a_plain_registry = tracing::subscriber::with_default(tracing_subscriber::registry(), current_panic_message);

        assert!(matches!(under_no_subscriber, PanicMessage::FixedOnly), "{under_no_subscriber:?}");
        assert!(matches!(under_a_plain_registry, PanicMessage::FixedOnly), "{under_a_plain_registry:?}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn under_a_build_a_panic_sends_what_the_build_chose() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_panic_message(PanicMessage::Full));

        let chosen = current_panic_message();
        telemetry.shutdown().await.unwrap();

        assert!(matches!(chosen, PanicMessage::Full), "{chosen:?}");
    }

    #[test]
    fn the_panic_hook_reports_each_panic_once() {
        install_panic_hook();
        install_panic_hook();

        let (sender, receiver) = std::sync::mpsc::channel();
        let subscriber = tracing_subscriber::registry().with(TestSubscriberLayer::new(sender));

        tracing::subscriber::with_default(subscriber, || {
            let _ = std::panic::catch_unwind(|| panic!("boom"));
        });

        assert_eq!(receiver.try_iter().filter(|message| message == "event|exception").count(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn with_metrics_a_recorded_counter_is_exported() {
        let _global_meter_provider = lock_global_meter_provider().await;
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_metrics(true));

        let counter = opentelemetry::global::meter("tests").u64_counter("invites_sent").build();
        counter.add(2, &[KeyValue::new("channel", "email")]);
        counter.add(3, &[KeyValue::new("channel", "email")]);
        telemetry.shutdown().await.unwrap();

        let metrics: Vec<_> = client
            .items("Metric")
            .into_iter()
            .filter(|item| item["data"]["baseData"]["metrics"][0]["name"] == "invites_sent")
            .collect();
        assert_eq!(metrics.len(), 1);
        assert_eq!(metrics[0]["data"]["baseData"]["metrics"][0]["value"], 5.0);
        assert_eq!(metrics[0]["data"]["baseData"]["properties"]["channel"], "email");
        assert_eq!(metrics[0]["tags"]["ai.cloud.role"], "namespace.name");
    }

    /// A `GET` of an invite link with a query string, from a client behind two proxies, the last of which also names the client in its own header.
    fn invite_request() -> Request<Body> {
        Request::builder()
            .uri("/invite/abc123?next=/x")
            .header("x-forwarded-for", "203.0.113.7, 198.51.100.1")
            .header("cf-connecting-ip", "192.0.2.9")
            .body(Body::empty())
            .unwrap()
    }

    /// An app whose one route takes a path parameter.
    fn invite_app(telemetry: &AppInsightsComplete<(), ()>) -> Router<()> {
        Router::new().route("/invite/{token}", get(logging_handler)).layer(telemetry.layer())
    }

    /// Asserts that the captured telemetry mentions none of the given strings anywhere.
    fn assert_never_sent(client: &CapturingClient, secrets: &[&str]) {
        let raw = client.raw();

        for secret in secrets {
            assert!(!raw.contains(secret), "`{secret}` was sent: {raw}");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn by_default_the_full_uri_and_the_forwarded_for_address_are_recorded() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client));
        let mut app = invite_app(&telemetry);

        assert_eq!(send(&mut app, invite_request()).await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["data"]["baseData"]["name"], "GET /invite/{token}");
        assert_eq!(requests[0]["data"]["baseData"]["url"], "/invite/abc123?next=/x");
        assert_eq!(requests[0]["data"]["baseData"]["source"], "203.0.113.7");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_route_template_mapper_records_the_route_instead_of_the_path_and_query() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_logs(true).with_url_mapper(url_mapper::route_template));
        let mut app = invite_app(&telemetry);

        assert_eq!(send(&mut app, invite_request()).await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["data"]["baseData"]["url"], "/invite/{token}");
        assert_eq!(requests[0]["data"]["baseData"]["properties"]["url.full"], "/invite/{token}");
        assert_eq!(messages_saying(&client, "loading the page").len(), 1);
        assert_never_sent(&client, &["abc123", "next"]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_route_template_mapper_records_the_path_of_a_request_no_route_matched() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_url_mapper(url_mapper::route_template));
        let mut app = invite_app(&telemetry);

        assert_eq!(get_status(&mut app, "/nowhere?next=/x").await, StatusCode::NOT_FOUND);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["data"]["baseData"]["url"], "/nowhere");
        assert_never_sent(&client, &["next"]);
    }

    /// The `url` of the one captured request.
    fn recorded_url(client: &CapturingClient) -> serde_json::Value {
        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);

        requests[0]["data"]["baseData"]["url"].clone()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_strict_route_mapper_records_the_route_of_a_request_a_route_matched() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_logs(true).with_url_mapper(url_mapper::route_template_or_unmatched));
        let mut app = invite_app(&telemetry);

        assert_eq!(send(&mut app, invite_request()).await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        assert_eq!(recorded_url(&client), "/invite/{token}");
        assert_never_sent(&client, &["abc123", "next"]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_strict_route_mapper_records_a_placeholder_for_a_request_no_route_matched() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_logs(true).with_url_mapper(url_mapper::route_template_or_unmatched));
        let mut app = invite_app(&telemetry);

        assert_eq!(get_status(&mut app, "/invite/abc123/extra?next=/x").await, StatusCode::NOT_FOUND);
        telemetry.shutdown().await.unwrap();

        assert_eq!(recorded_url(&client), url_mapper::UNMATCHED);
        assert_never_sent(&client, &["abc123", "next"]);
    }

    /// Sends the invite request through an app whose telemetry layer wraps the router from outside, the way a
    /// `tower::ServiceBuilder` around the router does, so the layer runs before the router has matched the request.
    async fn send_through_a_layer_around_the_router(telemetry: &AppInsightsComplete<(), ()>) -> StatusCode {
        let router: Router<()> = Router::new().route("/invite/{token}", get(logging_handler));
        let app = tower::Layer::layer(&telemetry.layer(), router);

        tower::ServiceExt::oneshot(app, invite_request()).await.unwrap().status()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_strict_route_mapper_records_a_placeholder_when_the_layer_wraps_the_router() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_logs(true).with_url_mapper(url_mapper::route_template_or_unmatched));

        assert_eq!(send_through_a_layer_around_the_router(&telemetry).await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        assert_eq!(recorded_url(&client), url_mapper::UNMATCHED);
        assert_never_sent(&client, &["abc123", "next"]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_route_template_mapper_records_the_path_when_the_layer_wraps_the_router() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_url_mapper(url_mapper::route_template));

        assert_eq!(send_through_a_layer_around_the_router(&telemetry).await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        assert_eq!(recorded_url(&client), "/invite/abc123");
        assert_never_sent(&client, &["next"]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_path_mapper_records_the_path_without_the_query() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_url_mapper(url_mapper::path));
        let mut app = invite_app(&telemetry);

        assert_eq!(send(&mut app, invite_request()).await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["data"]["baseData"]["url"], "/invite/abc123");
        assert_never_sent(&client, &["next"]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn without_a_client_address_header_no_ip_is_recorded() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_logs(true).with_client_address_header(None));
        let mut app = invite_app(&telemetry);

        assert_eq!(send(&mut app, invite_request()).await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);
        assert!(requests[0]["data"]["baseData"].get("source").is_none());
        assert!(requests[0]["data"]["baseData"]["properties"].get("client.address").is_none());
        assert_eq!(messages_saying(&client, "loading the page").len(), 1);
        assert_never_sent(&client, &["203.0.113.7", "198.51.100.1", "192.0.2.9"]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_client_address_comes_from_the_configured_header() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_client_address_header(HeaderName::from_static("cf-connecting-ip")));
        let mut app = invite_app(&telemetry);

        assert_eq!(send(&mut app, invite_request()).await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["data"]["baseData"]["source"], "192.0.2.9");
        assert_never_sent(&client, &["203.0.113.7", "198.51.100.1"]);
    }

    #[test]
    fn the_client_address_is_the_ip_address_of_the_first_entry() {
        let x_forwarded_for = HeaderName::from_static("x-forwarded-for");
        let forwarded = http::header::FORWARDED;

        let cases: &[(&HeaderName, &str, Option<&str>)] = &[
            (&x_forwarded_for, "203.0.113.7, 198.51.100.1", Some("203.0.113.7")),
            (&x_forwarded_for, " 203.0.113.7 ", Some("203.0.113.7")),
            (&x_forwarded_for, "203.0.113.7:4711", Some("203.0.113.7")),
            (&x_forwarded_for, "2001:db8::1, 198.51.100.1", Some("2001:db8::1")),
            (&x_forwarded_for, "[2001:db8::1]:4711", Some("2001:db8::1")),
            (&x_forwarded_for, "[2001:db8::1]", Some("2001:db8::1")),
            (&x_forwarded_for, "", None),
            (&x_forwarded_for, " , 198.51.100.1", None),
            (&x_forwarded_for, "not an address", None),
            (&x_forwarded_for, "for=192.0.2.60", None),
            (&forwarded, "for=192.0.2.60;proto=http;by=203.0.113.43", Some("192.0.2.60")),
            (&forwarded, "proto=https; For=\"[2001:db8:cafe::17]:4711\", for=192.0.2.1", Some("2001:db8:cafe::17")),
            (&forwarded, "for=_hidden, for=192.0.2.1", None),
            (&forwarded, "for=unknown", None),
            (&forwarded, "by=203.0.113.43", None),
        ];

        for (header, value, expected) in cases {
            let address = client_address(header, value).map(|address| address.to_string());

            assert_eq!(address.as_deref(), *expected, "{header}: {value}");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_header_without_an_ip_address_records_an_unknown_client_address() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client));
        let mut app = invite_app(&telemetry);

        let request = Request::builder().uri("/invite/abc123").header("x-forwarded-for", "").body(Body::empty()).unwrap();
        assert_eq!(send(&mut app, request).await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["data"]["baseData"]["source"], "unknown");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_client_address_can_come_from_a_forwarded_header() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_client_address_header(http::header::FORWARDED));
        let mut app = invite_app(&telemetry);

        let request = Request::builder()
            .uri("/invite/abc123")
            .header("forwarded", "for=192.0.2.60;proto=https;by=203.0.113.43, for=198.51.100.1")
            .body(Body::empty())
            .unwrap();
        assert_eq!(send(&mut app, request).await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["data"]["baseData"]["source"], "192.0.2.60");
        assert_never_sent(&client, &["203.0.113.43", "198.51.100.1", "proto="]);
    }

    /// A handler for an invite link whose token matches no invite.
    async fn missing_invite_handler() -> StatusCode {
        tracing::warn!("no such invite");

        StatusCode::NOT_FOUND
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_privacy_options_logs_and_a_500_cutoff_work_together() {
        let client = CapturingClient::default();
        let insights = exporting(&client)
            .with_logs(true)
            .with_url_mapper(url_mapper::route_template)
            .with_client_address_header(None)
            .with_success_filter(|status| status.as_u16() < 500);
        let (_guard, telemetry) = install(insights);
        let mut app: Router<()> = Router::new().route("/invite/{token}", get(missing_invite_handler)).layer(telemetry.layer());

        assert_eq!(send(&mut app, invite_request()).await, StatusCode::NOT_FOUND);
        telemetry.shutdown().await.unwrap();

        let requests = client.items("Request");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["data"]["baseData"]["url"], "/invite/{token}");
        assert_eq!(requests[0]["data"]["baseData"]["responseCode"], "404");
        assert_eq!(requests[0]["data"]["baseData"]["success"], true);
        assert!(requests[0]["data"]["baseData"].get("source").is_none());
        assert!(client.items("Exception").is_empty());

        let messages = messages_saying(&client, "no such invite");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["data"]["baseData"]["severityLevel"], 2);
        assert_eq!(messages[0]["tags"]["ai.operation.id"], requests[0]["tags"]["ai.operation.id"]);

        assert_never_sent(&client, &["abc123", "next", "203.0.113.7", "198.51.100.1", "192.0.2.9"]);
    }

    /// Serializes the tests that install a global meter provider, so one test's counter never lands in another test's provider.
    async fn lock_global_meter_provider() -> tokio::sync::MutexGuard<'static, ()> {
        static GLOBAL_METER_PROVIDER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

        GLOBAL_METER_PROVIDER.lock().await
    }

    /// An HTTP client that never answers, like an Application Insights that cannot be reached.
    #[derive(Debug)]
    struct SilentClient;

    #[async_trait::async_trait]
    impl HttpClient for SilentClient {
        async fn send_bytes(&self, _request: Request<axum::body::Bytes>) -> Result<Response<axum::body::Bytes>, Box<dyn Error + Send + Sync>> {
            std::future::pending().await
        }
    }

    /// Builds telemetry for every signal that sends to a silent endpoint, and leaves a span, a log, and a metric waiting.
    fn waiting_on_a_silent_endpoint(shutdown_timeout: Duration) -> (tracing::subscriber::DefaultGuard, AppInsightsComplete<(), ()>) {
        let insights = AppInsights::default()
            .with_connection_string(CONNECTION_STRING.to_owned())
            .with_service_config("namespace", "name", "servername")
            .with_client(SilentClient)
            .with_logs(true)
            .with_metrics(true)
            .with_shutdown_timeout(shutdown_timeout);
        let (guard, telemetry) = install(insights);

        tracing::info_span!("job").in_scope(|| tracing::info!("working"));
        opentelemetry::global::meter("tests").u64_counter("jobs").build().add(1, &[]);

        (guard, telemetry)
    }

    /// Asserts that the call gave up at the timeout, well before the 30 seconds an export may take, and named every signal it gave up on.
    fn assert_gave_up_at_the_timeout(result: Result<(), Box<dyn Error + Send + Sync>>, elapsed: Duration, timeout: Duration) {
        assert!(elapsed >= timeout, "returned before the timeout, after {elapsed:?}");
        assert!(elapsed < Duration::from_secs(5), "blocked past the timeout, for {elapsed:?}");

        let error = result.unwrap_err().to_string();
        for signal in ["traces", "logs", "metrics"] {
            assert!(error.contains(&format!("{signal}: did not finish within {timeout:?}")), "{error}");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn shutdown_gives_up_at_its_timeout_when_ingestion_never_answers() {
        let _global_meter_provider = lock_global_meter_provider().await;
        let timeout = Duration::from_millis(500);
        let (_guard, telemetry) = waiting_on_a_silent_endpoint(timeout);

        let started = Instant::now();
        let result = telemetry.shutdown().await;

        assert_gave_up_at_the_timeout(result, started.elapsed(), timeout);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn force_flush_gives_up_at_its_timeout_when_ingestion_never_answers() {
        let _global_meter_provider = lock_global_meter_provider().await;
        let timeout = Duration::from_millis(500);
        let (_guard, telemetry) = waiting_on_a_silent_endpoint(timeout);

        let started = Instant::now();
        let result = telemetry.force_flush().await;

        assert_gave_up_at_the_timeout(result, started.elapsed(), timeout);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_zero_shutdown_timeout_gives_up_at_once() {
        let _global_meter_provider = lock_global_meter_provider().await;
        let (_guard, telemetry) = waiting_on_a_silent_endpoint(Duration::ZERO);

        let started = Instant::now();
        let result = telemetry.shutdown().await;

        assert_gave_up_at_the_timeout(result, started.elapsed(), Duration::ZERO);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_shutdown_timeout_of_duration_max_waits_for_every_signal() {
        let _global_meter_provider = lock_global_meter_provider().await;
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_logs(true).with_metrics(true).with_shutdown_timeout(Duration::MAX));

        tracing::info_span!("job").in_scope(|| tracing::info!("working"));
        opentelemetry::global::meter("tests").u64_counter("jobs").build().add(1, &[]);
        telemetry.shutdown().await.unwrap();

        assert_eq!(client.items("RemoteDependency").len(), 1);
        assert_eq!(messages_saying(&client, "working").len(), 1);
        assert_eq!(client.items("Metric").len(), 1);
    }

    /// An HTTP client that holds every post until the test opens its gate, then keeps it as `CapturingClient` does.
    #[derive(Clone, Debug)]
    struct GatedClient {
        capturing: CapturingClient,
        /// Notified when a post reaches the gate.
        arrived: Arc<tokio::sync::Notify>,
        /// Closed until the test adds a permit.
        gate: Arc<tokio::sync::Semaphore>,
        /// Notified when a post has been kept.
        kept: Arc<tokio::sync::Notify>,
    }

    impl Default for GatedClient {
        fn default() -> Self {
            Self {
                capturing: CapturingClient::default(),
                arrived: Arc::default(),
                gate: Arc::new(tokio::sync::Semaphore::new(0)),
                kept: Arc::default(),
            }
        }
    }

    #[async_trait::async_trait]
    impl HttpClient for GatedClient {
        async fn send_bytes(&self, request: Request<axum::body::Bytes>) -> Result<Response<axum::body::Bytes>, Box<dyn Error + Send + Sync>> {
            self.arrived.notify_one();
            let _permit = self.gate.acquire().await?;

            let response = self.capturing.send_bytes(request).await;
            self.kept.notify_one();

            response
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn dropping_the_shutdown_future_does_not_stop_the_shutdown() {
        let _global_meter_provider = lock_global_meter_provider().await;
        let client = GatedClient::default();
        let insights = AppInsights::default()
            .with_connection_string(CONNECTION_STRING.to_owned())
            .with_service_config("namespace", "name", "servername")
            .with_client(client.clone())
            .with_logs(true)
            .with_metrics(true)
            .with_shutdown_timeout(Duration::from_secs(30));
        let (_guard, telemetry) = install(insights);

        tracing::info_span!("job").in_scope(|| tracing::info!("working"));
        opentelemetry::global::meter("tests").u64_counter("jobs").build().add(1, &[]);

        // Drop the shutdown once its first upload is held at the gate, as `tokio::time::timeout` would.
        tokio::select! {
            biased;
            result = telemetry.shutdown() => panic!("the shutdown finished while its upload was held: {result:?}"),
            () = client.arrived.notified() => {}
        }

        client.gate.add_permits(1);

        let everything_kept = async {
            let capturing = &client.capturing;

            while capturing.items("RemoteDependency").is_empty() || messages_saying(capturing, "working").is_empty() || capturing.items("Metric").is_empty() {
                client.kept.notified().await;
            }
        };
        tokio::time::timeout(Duration::from_secs(30), everything_kept).await.unwrap();

        let error = telemetry.shutdown().await.unwrap_err().to_string();
        for signal in ["traces", "logs", "metrics"] {
            assert!(error.contains(&format!("{signal}: Shutdown already invoked")), "{error}");
        }
    }

    /// An operation that takes no time.
    fn finishing(signal: &'static str) -> ProviderOperation {
        (signal, Box::new(|_| Ok(())))
    }

    #[test]
    fn with_no_time_limit_every_operation_is_waited_for() {
        assert!(run_with_timeout(vec![finishing("traces"), finishing("logs")], Duration::MAX).is_ok());
    }

    #[test]
    fn a_zero_timeout_names_the_operations_still_running() {
        let (_release, released) = std::sync::mpsc::channel::<()>();
        let stuck: ProviderOperation = (
            "metrics",
            Box::new(move |_| {
                let _ = released.recv();
                Ok(())
            }),
        );

        let error = run_with_timeout(vec![stuck], Duration::ZERO).unwrap_err().to_string();

        assert_eq!(error, "metrics: did not finish within 0ns");
    }

    #[test]
    fn a_panicked_operation_is_reported_as_a_panic_without_waiting_for_the_timeout() {
        let panicking: ProviderOperation = ("logs", Box::new(|_| panic!("the logger provider broke")));

        let started = Instant::now();
        let error = run_with_timeout(vec![finishing("traces"), panicking], Duration::from_secs(60)).unwrap_err().to_string();

        assert_eq!(error, "logs: panicked before it finished");
        assert!(started.elapsed() < Duration::from_secs(30), "waited for the timeout");
    }

    #[tokio::test]
    async fn on_a_current_thread_runtime_shutdown_sends_every_signal() {
        let _global_meter_provider = lock_global_meter_provider().await;
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_logs(true).with_metrics(true));
        let mut app: Router<()> = Router::new().route("/page", get(logging_handler)).layer(telemetry.layer());

        assert_eq!(get_status(&mut app, "/page").await, StatusCode::OK);
        opentelemetry::global::meter("tests").u64_counter("pages").build().add(1, &[]);
        telemetry.shutdown().await.unwrap();

        assert_eq!(client.items("Request").len(), 1);
        assert_eq!(messages_saying(&client, "loading the page").len(), 1);
        assert_eq!(client.items("Metric").len(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn from_a_task_on_a_single_worker_runtime_shutdown_sends_what_is_waiting() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_logs(true));
        let mut app: Router<()> = Router::new().route("/page", get(logging_handler)).layer(telemetry.layer());

        assert_eq!(get_status(&mut app, "/page").await, StatusCode::OK);
        tokio::spawn(telemetry.shutdown()).await.unwrap().unwrap();

        assert_eq!(client.items("Request").len(), 1);
        assert_eq!(messages_saying(&client, "loading the page").len(), 1);
    }

    #[test]
    fn once_the_runtime_is_gone_shutdown_fails_at_once() {
        let client = CapturingClient::default();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (guard, telemetry) = runtime.block_on(async { install(exporting(&client).with_logs(true).with_shutdown_timeout(Duration::from_secs(60))) });

        drop(guard);
        drop(runtime);

        let started = Instant::now();
        let error = futures::executor::block_on(telemetry.shutdown()).unwrap_err().to_string();

        assert!(started.elapsed() < Duration::from_secs(30), "waited for the timeout");
        assert!(error.contains("traces: ") && error.contains("logs: "), "{error}");
        assert!(!error.contains("did not finish"), "{error}");
    }

    /// Runs the function on a thread of its own, and tells whether it returned within the limit.
    fn returns_within(limit: Duration, function: impl FnOnce() + Send + 'static) -> bool {
        let (sender, receiver) = std::sync::mpsc::channel();

        std::thread::spawn(move || {
            function();
            let _ = sender.send(());
        });

        receiver.recv_timeout(limit).is_ok()
    }

    #[test]
    fn an_abandoned_pipeline_lets_go_of_its_providers_without_blocking_a_current_thread_runtime() {
        let returned = returns_within(Duration::from_secs(10), || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();

            runtime.block_on(async {
                let insights = exporting(&CapturingClient::default()).with_logs(true).with_metrics(true).with_live_metrics(true);
                let (dispatch, complete) = tracing::subscriber::with_default(tracing::subscriber::NoSubscriber::default(), || insights.build()).unwrap();

                drop(dispatch);
                complete.abandon();
            });
        });

        assert!(returned, "letting go of the providers blocked the runtime");
    }

    #[test]
    fn the_shutdown_timeout_defaults_to_three_seconds() {
        let insights: AppInsights<Ready> = AppInsights::default().with_connection_string(None).with_service_config("namespace", "name", "servername");

        assert_eq!(insights.shutdown_timeout, Duration::from_secs(3));
    }

    // Trace context, browser cookies, and a request path that never panics.

    const TRACE_ID: &str = "4bf92f3577b34da6a3ce929d0e0e4736";
    const PARENT_ID: &str = "00f067aa0ba902b7";

    /// Sends one `GET /page` with the given headers through an app built from the insights, and returns the one `Request` envelope.
    async fn page_with_headers(insights: AppInsights<Ready, CapturingClient>, headers: &[(&str, &str)]) -> serde_json::Value {
        let client = insights.client.clone();
        let (_guard, telemetry) = install(insights);
        let mut app: Router<()> = Router::new().route("/page", get(|| async { "page" })).layer(telemetry.layer());

        let mut request = Request::builder().uri("/page");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }

        assert_eq!(send(&mut app, request.body(Body::empty()).unwrap()).await, StatusCode::OK);
        telemetry.shutdown().await.unwrap();

        let mut requests = client.items("Request");
        assert_eq!(requests.len(), 1);

        requests.remove(0)
    }

    fn traceparent(trace_id: &str, parent_id: &str) -> String {
        format!("00-{trace_id}-{parent_id}-01")
    }

    /// Asserts that the request is the root of a trace of its own.
    fn assert_fresh_trace(request: &serde_json::Value) {
        let tags = &request["tags"];

        assert_ne!(tags["ai.operation.id"], TRACE_ID, "{request}");
        assert!(tags.get("ai.operation.parentId").is_none(), "{request}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_valid_traceparent_makes_the_remote_span_the_requests_parent() {
        let client = CapturingClient::default();
        let header = traceparent(TRACE_ID, PARENT_ID);
        let request = page_with_headers(exporting(&client).with_trace_context(true), &[("traceparent", &header), ("tracestate", "vendor=value")]).await;

        assert_eq!(request["tags"]["ai.operation.id"], TRACE_ID, "{request}");
        assert_eq!(request["tags"]["ai.operation.parentId"], PARENT_ID, "{request}");
        assert_ne!(request["data"]["baseData"]["id"], PARENT_ID);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_traceparent_that_is_not_sampled_is_still_exported_as_a_child_of_the_caller() {
        let client = CapturingClient::default();
        let header = format!("00-{TRACE_ID}-{PARENT_ID}-00");
        let request = page_with_headers(exporting(&client).with_trace_context(true), &[("traceparent", &header)]).await;

        assert_eq!(request["tags"]["ai.operation.id"], TRACE_ID, "{request}");
        assert_eq!(request["tags"]["ai.operation.parentId"], PARENT_ID, "{request}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_malformed_or_absent_traceparent_starts_a_fresh_trace() {
        let all_zero = traceparent("00000000000000000000000000000000", PARENT_ID);
        let bad_version = format!("ff-{TRACE_ID}-{PARENT_ID}-01");
        let uppercase = traceparent(&TRACE_ID.to_uppercase(), PARENT_ID);
        let plus_prefixed = traceparent(&format!("+{}", &TRACE_ID[1..]), PARENT_ID);

        for header in [
            None,
            Some("garbage"),
            Some(""),
            Some(all_zero.as_str()),
            Some(bad_version.as_str()),
            Some(uppercase.as_str()),
            Some("00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7"),
            Some("00-1-1-01"),
            Some(plus_prefixed.as_str()),
        ] {
            let client = CapturingClient::default();
            let headers: Vec<(&str, &str)> = header.map(|header| ("traceparent", header)).into_iter().collect();
            let request = page_with_headers(exporting(&client).with_trace_context(true), &headers).await;

            assert_fresh_trace(&request);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_traceparent_is_ignored_unless_trace_context_is_on() {
        let header = traceparent(TRACE_ID, PARENT_ID);

        for insights in [exporting(&CapturingClient::default()), exporting(&CapturingClient::default()).with_trace_context(false)] {
            let request = page_with_headers(insights, &[("traceparent", &header)]).await;

            assert_fresh_trace(&request);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn valid_browser_cookies_become_the_requests_user_and_session_tags() {
        let client = CapturingClient::default();
        let request = page_with_headers(
            exporting(&client).with_browser_session(true),
            &[
                ("cookie", "theme=dark; ai_user=aB3+/=_-xyz|2026-12-11T10:00:00.000Z"),
                ("cookie", "ai_session=Sess123|1765447200000|1765447300000; other=1"),
            ],
        )
        .await;

        assert_eq!(request["tags"]["ai.user.id"], "aB3+/=_-xyz", "{request}");
        assert_eq!(request["tags"]["ai.session.id"], "Sess123", "{request}");

        // The anonymous ids never pose as the signed-in user.
        assert!(request["tags"].get("ai.user.authUserId").is_none(), "{request}");
        assert!(request["data"]["baseData"]["properties"].get("user.id").is_none(), "{request}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn malformed_oversize_and_absent_browser_cookies_add_nothing() {
        let oversize = format!("ai_user={}|x", "a".repeat(65));
        let cases = [
            "",
            "theme=dark",
            "ai_user=|2026",
            "ai_user",
            "ai_user=bad id|x",
            "ai_user=bad<id>|x",
            "ai_session=%41%42|x",
            oversize.as_str(),
        ];

        for cookie in cases {
            let client = CapturingClient::default();
            let headers: Vec<(&str, &str)> = if cookie.is_empty() { Vec::new() } else { vec![("cookie", cookie)] };
            let request = page_with_headers(exporting(&client).with_browser_session(true), &headers).await;

            assert!(request["tags"].get("ai.user.id").is_none(), "{cookie}: {request}");
            assert!(request["tags"].get("ai.session.id").is_none(), "{cookie}: {request}");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_sixty_four_character_id_is_the_longest_taken() {
        let client = CapturingClient::default();
        let id = "a".repeat(64);
        let request = page_with_headers(exporting(&client).with_browser_session(true), &[("cookie", &format!("ai_user={id}"))]).await;

        assert_eq!(request["tags"]["ai.user.id"], id.as_str());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn browser_cookies_are_not_read_unless_browser_session_is_on() {
        let client = CapturingClient::default();
        let request = page_with_headers(exporting(&client), &[("cookie", "ai_user=abc|x; ai_session=def|y")]).await;

        assert!(request["tags"].get("ai.user.id").is_none(), "{request}");
        assert!(request["tags"].get("ai.session.id").is_none(), "{request}");
        assert!(!client.raw().contains("abc"));
    }

    #[test]
    fn a_cookie_that_is_not_ascii_does_not_hide_the_ids_beside_it() {
        let mut headers = HeaderMap::new();
        headers.append(http::header::COOKIE, HeaderValue::from_bytes(b"name=caf\xc3\xa9; ai_user=abc|x; ai_session=def|y").unwrap());

        assert_eq!(
            BrowserSession::from_headers(&headers),
            BrowserSession {
                user_id: Some("abc".to_owned()),
                session_id: Some("def".to_owned())
            }
        );

        // The id itself must still be ASCII.
        let mut headers = HeaderMap::new();
        headers.append(http::header::COOKIE, HeaderValue::from_bytes(b"ai_user=ab\xc3\xa9|x").unwrap());

        assert_eq!(BrowserSession::from_headers(&headers), BrowserSession::default());
    }

    #[test]
    fn the_first_valid_cookie_of_each_name_wins() {
        let mut headers = HeaderMap::new();
        headers.append(http::header::COOKIE, HeaderValue::from_static("ai_user=bad id|x; ai_user=first|x; ai_user=second|x"));

        assert_eq!(
            BrowserSession::from_headers(&headers),
            BrowserSession {
                user_id: Some("first".to_owned()),
                session_id: None
            }
        );
    }

    /// A body that cannot be serialized, as an app's own types sometimes cannot be.
    #[derive(Clone, Debug, Default, Deserialize)]
    struct Unserializable {}

    impl Serialize for Unserializable {
        fn serialize<S: serde::Serializer>(&self, _serializer: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("will not serialize"))
        }
    }

    impl AppInsightsError for Unserializable {
        fn message(&self) -> Option<String> {
            None
        }

        fn backtrace(&self) -> Option<String> {
            None
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_panic_mappers_status_that_is_no_http_status_answers_500() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_catch_panic(true).with_panic_mapper(|panic| (1000, WebError { status: 1000, message: panic })));
        let mut app: Router<()> = Router::new().route("/boom", get(secret_panicking_handler)).layer(telemetry.layer());

        let (status, content_type, body) = get_boom(&mut app).await;
        telemetry.shutdown().await.unwrap();

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(content_type.as_ref().map(HeaderValue::as_bytes), Some(&b"application/json"[..]));
        assert_eq!(body, DEFAULT_PANIC_BODY);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_panic_mappers_error_that_will_not_serialize_answers_the_default_body() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_catch_panic(true).with_panic_mapper(|_panic| (503, Unserializable {})));
        let mut app: Router<()> = Router::new().route("/boom", get(secret_panicking_handler)).layer(telemetry.layer());

        let (status, _content_type, body) = get_boom(&mut app).await;
        telemetry.shutdown().await.unwrap();

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body, DEFAULT_PANIC_BODY);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_error_type_that_will_not_serialize_never_panics_the_request() {
        let client = CapturingClient::default();
        let (_guard, telemetry) = install(exporting(&client).with_error_type::<Unserializable>());
        let mut app: Router<()> = Router::new().route("/fail", get(|| async { (StatusCode::BAD_REQUEST, "no") })).layer(telemetry.layer());

        let response = respond(&mut app, Request::builder().uri("/fail").body(Body::empty()).unwrap()).await;
        telemetry.shutdown().await.unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(client.items("Request").len(), 1);
    }
}
