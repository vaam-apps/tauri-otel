//! The OTLP/HTTP exporters, and the value that keeps them alive.

use std::{collections::HashMap, sync::Arc, time::Duration};

use opentelemetry::{logs::LoggerProvider as _, trace::TracerProvider as _};
use opentelemetry_otlp::{
    Compression, LogExporter, Protocol, SpanExporter, WithExportConfig as _, WithHttpConfig as _,
};
use opentelemetry_sdk::{
    logs::SdkLoggerProvider,
    trace::{BatchSpanProcessor, Sampler, SdkTracerProvider, SpanData, SpanProcessor as _},
    Resource,
};
use tracing::Level;

use crate::{
    error::{Error, Result},
    floor::Floor,
};

/// The instrumentation scope of everything the Rust side produces.
pub(crate) const SCOPE: &str = env!("CARGO_PKG_NAME");

/// How long each of the three pipelines may take to drain on shutdown.
///
/// Shutdown runs on `RunEvent::Exit`, which is the user quitting the app. An
/// unbounded shutdown waits out the export timeout (10 s by default) against
/// a collector that has gone quiet, and to the user that is an app that will
/// not close. Whatever has not left after this is dropped.
pub(crate) const SHUTDOWN_BUDGET: Duration = Duration::from_secs(1);

/// Everything the builder collected that the pipeline reads.
#[derive(Debug, Clone)]
pub(crate) struct Settings {
    pub endpoint: Option<String>,
    pub headers: HashMap<String, String>,
    pub timeout: Duration,
    pub sample_ratio: f64,
    pub export_floor: Level,
    pub breadcrumbs: usize,
    pub app_logs: Option<AppLogs>,
}

/// The app's own log exporter ([`crate::Builder::log_exporter`]), kept as a
/// way to build a logger over it: `LogExporter` is not object-safe, and the
/// builder has to stay `Clone`.
#[derive(Clone)]
pub(crate) struct AppLogs(Arc<dyn Fn(&Resource) -> SdkLoggerProvider + Send + Sync>);

impl AppLogs {
    pub(crate) fn new<E>(exporter: E) -> Self
    where
        E: opentelemetry_sdk::logs::LogExporter + Clone + Send + Sync + 'static,
    {
        Self(Arc::new(move |resource| logger(resource, exporter.clone())))
    }
}

impl std::fmt::Debug for AppLogs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AppLogs(..)")
    }
}

/// Whether anything leaves the process, and if not, why.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Status {
    /// Spans and log records at or above the floor are being exported.
    Exporting {
        /// The collector's base URL, as configured.
        endpoint: String,
    },
    /// Nothing is exported. Logging to the console, where enabled, goes on.
    LocalOnly {
        /// Why: no endpoint was configured, or the pipeline would not build.
        reason: String,
    },
    /// Log records at or above the floor, breadcrumbs included, go to the
    /// exporter the app gave ([`crate::Builder::log_exporter`]). The plugin
    /// sends nothing to a collector itself: spans stay local.
    AppLogs {
        /// Why spans stay local: no endpoint was configured, or the span
        /// pipeline would not build.
        reason: String,
    },
}

/// The installed pipeline, managed as Tauri state.
///
/// Reach it with [`crate::OtelExt::otel`].
pub struct Otel {
    status: Status,
    tracer: Option<SdkTracerProvider>,
    logger: Option<SdkLoggerProvider>,
    /// The webview's spans have their own processor because they arrive
    /// finished, with ids that must be kept, and the SDK's tracer always mints
    /// its own (`opentelemetry_sdk` 0.33, `Tracer::build_with_context`).
    webview_spans: Option<BatchSpanProcessor>,
    pub(crate) floor: Arc<Floor>,
}

impl std::fmt::Debug for Otel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Otel")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl Otel {
    /// Builds the exporters. Never fails: an error becomes
    /// [`Status::LocalOnly`] (or [`Status::AppLogs`], when the app gave a log
    /// exporter) with the error as the reason.
    pub(crate) fn build(settings: &Settings, resource: &Resource) -> Self {
        let app_logger = settings.app_logs.as_ref().map(|app| (app.0)(resource));
        let local = |reason: String, logger: Option<SdkLoggerProvider>| {
            let status = if logger.is_some() {
                Status::AppLogs { reason }
            } else {
                Status::LocalOnly { reason }
            };
            Self::assemble(settings, status, None, logger)
        };
        let Some(endpoint) = settings
            .endpoint
            .as_deref()
            .filter(|e| !e.trim().is_empty())
        else {
            return local("no OTLP endpoint is configured".into(), app_logger);
        };
        match exporters(endpoint, settings) {
            Ok((spans, webview, logs)) => Self::assemble(
                settings,
                Status::Exporting {
                    endpoint: endpoint.to_owned(),
                },
                Some(span_pipeline(settings, resource, spans, webview)),
                // The app's exporter, when it gave one, replaces the OTLP one:
                // it owns where its records go, and when.
                Some(app_logger.unwrap_or_else(|| logger(resource, logs))),
            ),
            Err(error) => local(describe(&error), app_logger),
        }
    }

    /// The pipeline from its parts. Without a logger there is nothing to
    /// carry breadcrumbs to, so the floor keeps none.
    fn assemble(
        settings: &Settings,
        status: Status,
        spans: Option<(SdkTracerProvider, BatchSpanProcessor)>,
        logger: Option<SdkLoggerProvider>,
    ) -> Self {
        let breadcrumbs = if logger.is_some() {
            settings.breadcrumbs
        } else {
            0
        };
        let floor = Arc::new(Floor::new(
            settings.export_floor,
            breadcrumbs,
            logger.as_ref().map(|logger| logger.logger(SCOPE)),
        ));
        let (tracer, webview_spans) = spans.unzip();
        Self {
            status,
            tracer,
            logger,
            webview_spans,
            floor,
        }
    }

    /// Whether anything leaves the process, and if not, why.
    #[must_use]
    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Shorthand for "the status is [`Status::Exporting`]".
    #[must_use]
    pub fn is_exporting(&self) -> bool {
        matches!(self.status, Status::Exporting { .. })
    }

    /// The tracer provider, for code that wants an OpenTelemetry tracer
    /// directly rather than through `tracing`. `None` when not exporting.
    #[must_use]
    pub fn tracer_provider(&self) -> Option<&SdkTracerProvider> {
        self.tracer.as_ref()
    }

    pub(crate) fn tracer(&self) -> Option<opentelemetry_sdk::trace::Tracer> {
        self.tracer.as_ref().map(|provider| provider.tracer(SCOPE))
    }

    pub(crate) fn export_webview_span(&self, span: SpanData) {
        if let Some(processor) = &self.webview_spans {
            processor.on_end(span);
        }
    }

    /// Sends whatever is batched now, rather than at the next interval.
    ///
    /// Blocks until the exporters answer or time out, so call it off the UI
    /// thread. Failures are dropped: there is no caller who could act on them.
    pub fn flush(&self) {
        if let Some(tracer) = &self.tracer {
            let _ = tracer.force_flush();
        }
        if let Some(processor) = &self.webview_spans {
            let _ = processor.force_flush();
        }
        if let Some(logger) = &self.logger {
            let _ = logger.force_flush();
        }
    }

    /// Flushes and stops every exporter, giving each at most one second. The
    /// plugin calls it on `RunEvent::Exit`; calling it twice is harmless.
    ///
    /// The logger goes last, so a warning raised while the span exporters shut
    /// down is still exported.
    pub fn shutdown(&self) {
        if let Some(tracer) = &self.tracer {
            let _ = tracer.shutdown_with_timeout(SHUTDOWN_BUDGET);
        }
        if let Some(processor) = &self.webview_spans {
            let _ = processor.shutdown_with_timeout(SHUTDOWN_BUDGET);
        }
        if let Some(logger) = &self.logger {
            let _ = logger.shutdown_with_timeout(SHUTDOWN_BUDGET);
        }
    }
}

/// The Rust side's tracer provider, and the processor of the webview's spans.
fn span_pipeline<S, W>(
    settings: &Settings,
    resource: &Resource,
    spans: S,
    webview: W,
) -> (SdkTracerProvider, BatchSpanProcessor)
where
    S: opentelemetry_sdk::trace::SpanExporter + 'static,
    W: opentelemetry_sdk::trace::SpanExporter + 'static,
{
    let tracer = SdkTracerProvider::builder()
        .with_batch_exporter(spans)
        .with_resource(resource.clone())
        // Parent-based, so a span under a sampled webview parent stays
        // sampled: a ratio applied independently on each side of the IPC
        // produces traces missing their middle.
        .with_sampler(Sampler::ParentBased(Box::new(Sampler::TraceIdRatioBased(
            settings.sample_ratio,
        ))))
        .build();
    let mut webview_spans = BatchSpanProcessor::builder(webview).build();
    webview_spans.set_resource(resource);
    (tracer, webview_spans)
}

/// A batching logger over `exporter`, under the app's resource.
fn logger<L>(resource: &Resource, exporter: L) -> SdkLoggerProvider
where
    L: opentelemetry_sdk::logs::LogExporter + 'static,
{
    SdkLoggerProvider::builder()
        .with_batch_exporter(exporter)
        .with_resource(resource.clone())
        .build()
}

fn describe(error: &Error) -> String {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

/// The full URL a signal is posted to. OTLP/HTTP defines it as the base plus
/// `/v1/<signal>`, and `opentelemetry-otlp` appends that only to an endpoint
/// it read from the environment itself, never to one handed to
/// `with_endpoint`.
pub(crate) fn signal_url(endpoint: &str, signal: &str) -> String {
    format!("{}/v1/{signal}", endpoint.trim_end_matches('/'))
}

fn validate(endpoint: &str) -> Result<()> {
    let rest = endpoint
        .strip_prefix("https://")
        .or_else(|| endpoint.strip_prefix("http://"));
    match rest {
        Some(host) if !host.is_empty() && !host.starts_with('/') => Ok(()),
        _ => Err(Error::InvalidEndpoint {
            endpoint: endpoint.to_owned(),
        }),
    }
}

type Exporters = (SpanExporter, SpanExporter, LogExporter);

fn exporters(endpoint: &str, settings: &Settings) -> Result<Exporters> {
    validate(endpoint)?;
    let client = http_client()?;
    let span_exporter = || {
        SpanExporter::builder()
            .with_http()
            .with_protocol(Protocol::HttpBinary)
            .with_endpoint(signal_url(endpoint, "traces"))
            .with_timeout(settings.timeout)
            .with_headers(settings.headers.clone())
            .with_compression(Compression::Gzip)
            .with_http_client(client.clone())
            .build()
            .map_err(|source| Error::Exporter {
                signal: "span",
                source: Box::new(source),
            })
    };
    let logs = LogExporter::builder()
        .with_http()
        .with_protocol(Protocol::HttpBinary)
        .with_endpoint(signal_url(endpoint, "logs"))
        .with_timeout(settings.timeout)
        .with_headers(settings.headers.clone())
        .with_compression(Compression::Gzip)
        .with_http_client(client.clone())
        .build()
        .map_err(|source| Error::Exporter {
            signal: "log",
            source: Box::new(source),
        })?;
    Ok((span_exporter()?, span_exporter()?, logs))
}

/// The client every exporter posts through.
///
/// **Blocking**, because `opentelemetry_sdk`'s batch processors run on
/// dedicated OS threads and drive each export with
/// `futures_executor::block_on`; an async client there has no reactor.
/// **Built on a thread of its own**, because `reqwest::blocking` refuses to be
/// constructed inside a tokio runtime, and a Tauri plugin cannot know it is
/// not in one.
///
/// **TLS roots are the bundled Mozilla set (`webpki-roots`), never the
/// platform verifier.** `reqwest` 0.13's default rustls roots go through
/// `rustls-platform-verifier`, which on Android panics inside the handshake
/// unless a JNI hook ran first. An app that gets that hook wrong must still be
/// able to report that it did, so the telemetry path depends on nothing the
/// platform has to initialise. The cost: a collector behind a private or
/// interception CA is not trusted. The provider is `ring`, explicitly, so the
/// plugin never installs a process-wide crypto provider on the app's behalf.
#[expect(
    deprecated,
    reason = "rustls 0.23.48 deprecates the ring provider for lacking post-quantum key exchange; the plugin stays on ring until the provider is chosen again"
)]
fn http_client() -> Result<reqwest::blocking::Client> {
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|source| Error::HttpClient {
        source: Box::new(source),
    })?
    .with_root_certificates(roots)
    .with_no_client_auth();
    std::thread::spawn(move || {
        reqwest::blocking::Client::builder()
            .tls_backend_preconfigured(tls)
            .build()
    })
    .join()
    .map_err(|_| Error::HttpClient {
        source: "the OTLP client construction thread panicked".into(),
    })?
    .map_err(|source| Error::HttpClient {
        source: Box::new(source),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn settings(endpoint: Option<&str>) -> Settings {
        Settings {
            endpoint: endpoint.map(str::to_owned),
            headers: HashMap::new(),
            timeout: Duration::from_millis(200),
            sample_ratio: 1.0,
            export_floor: Level::WARN,
            breadcrumbs: 12,
            app_logs: None,
        }
    }

    #[test]
    fn signal_urls_hang_off_the_base() {
        assert_eq!(
            signal_url("https://otel.vaam.store", "traces"),
            "https://otel.vaam.store/v1/traces"
        );
        assert_eq!(
            signal_url("https://otel.vaam.store/", "logs"),
            "https://otel.vaam.store/v1/logs"
        );
        assert_eq!(
            signal_url("https://example.com/otlp", "logs"),
            "https://example.com/otlp/v1/logs"
        );
    }

    #[test]
    fn no_endpoint_is_local_only_and_harmless() {
        let otel = Otel::build(&settings(None), &Resource::builder().build());
        assert!(!otel.is_exporting());
        assert!(otel.tracer().is_none());
        otel.flush();
        otel.shutdown();
    }

    #[test]
    fn a_bad_endpoint_is_local_only_with_the_reason() {
        for endpoint in [
            "otel.vaam.store",
            "ftp://otel.vaam.store",
            "https://",
            "http:///x",
        ] {
            let otel = Otel::build(&settings(Some(endpoint)), &Resource::builder().build());
            match otel.status() {
                Status::LocalOnly { reason } => {
                    assert!(reason.contains("not an absolute http(s) URL"), "{reason}");
                }
                other => panic!("{endpoint:?} gave {other:?}"),
            }
        }
    }

    /// A collector that accepts the connection and then never answers is the
    /// worst case for quitting the app: every export waits out its timeout.
    /// Shutdown must not.
    #[test]
    fn shutdown_against_a_silent_collector_is_bounded() {
        use opentelemetry::trace::{Tracer as _, TracerProvider as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for stream in listener.incoming().flatten() {
                held.push(stream);
            }
        });
        let mut settings = settings(Some(&endpoint));
        settings.timeout = Duration::from_secs(10);
        let otel = Otel::build(&settings, &Resource::builder().build());
        otel.tracer_provider()
            .unwrap()
            .tracer("test")
            .in_span("unsendable", |_| {});
        otel.floor.offer(crate::floor::Record {
            level: Level::ERROR,
            target: "test".into(),
            message: "unsendable".into(),
            attributes: Vec::new(),
            span: None,
            timestamp: std::time::SystemTime::now(),
        });
        let started = std::time::Instant::now();
        otel.shutdown();
        let took = started.elapsed();
        assert!(took < Duration::from_secs(5), "shutdown took {took:?}");
    }

    fn record(level: Level, message: &str) -> crate::floor::Record {
        crate::floor::Record {
            level,
            target: "test".into(),
            message: message.into(),
            attributes: Vec::new(),
            span: None,
            timestamp: std::time::SystemTime::now(),
        }
    }

    fn bodies(exporter: &opentelemetry_sdk::logs::InMemoryLogExporter) -> Vec<String> {
        exporter
            .get_emitted_logs()
            .unwrap()
            .iter()
            .filter_map(|log| match log.record.body() {
                Some(opentelemetry::logs::AnyValue::String(body)) => Some(body.to_string()),
                _ => None,
            })
            .collect()
    }

    /// An app that keeps its logs itself gets every record the floor lets
    /// through, under the app's resource, and spans stay local.
    #[test]
    fn an_app_log_exporter_gets_the_records_behind_the_floor() {
        let exporter = opentelemetry_sdk::logs::InMemoryLogExporter::default();
        let mut settings = settings(None);
        settings.app_logs = Some(AppLogs::new(exporter.clone()));
        let resource = Resource::builder().with_service_name("my-app").build();
        let otel = Otel::build(&settings, &resource);
        match otel.status() {
            Status::AppLogs { reason } => assert!(reason.contains("no OTLP endpoint"), "{reason}"),
            other => panic!("{other:?}"),
        }
        assert!(!otel.is_exporting(), "nothing leaves through the plugin");
        assert!(otel.tracer().is_none(), "spans stay local");

        otel.floor.offer(record(Level::INFO, "kept for later"));
        otel.floor.offer(record(Level::WARN, "on its own"));
        otel.floor.offer(record(Level::ERROR, "it broke"));
        otel.flush();

        assert_eq!(
            bodies(&exporter),
            ["on its own", "breadcrumbs", "it broke"],
            "the floor and the breadcrumbs did not hold"
        );
        let logs = exporter.get_emitted_logs().unwrap();
        assert_eq!(
            logs[0]
                .resource
                .get(&opentelemetry::Key::from_static_str("service.name")),
            Some("my-app".into())
        );
        otel.shutdown();
    }

    /// With an endpoint too, spans go to the collector and the log records go
    /// to the app, not to the collector.
    #[test]
    fn an_app_log_exporter_replaces_the_otlp_one_beside_an_endpoint() {
        let exporter = opentelemetry_sdk::logs::InMemoryLogExporter::default();
        let mut settings = settings(Some("http://127.0.0.1:9"));
        settings.app_logs = Some(AppLogs::new(exporter.clone()));
        let otel = Otel::build(&settings, &Resource::builder().build());
        assert!(otel.is_exporting(), "{:?}", otel.status());
        assert!(otel.tracer().is_some());
        otel.floor.offer(record(Level::ERROR, "to the app"));
        if let Some(logger) = &otel.logger {
            let _ = logger.force_flush();
        }
        assert_eq!(bodies(&exporter), ["to the app"]);
        otel.shutdown();
    }

    /// A bad endpoint still leaves the app's logs flowing, and says why spans
    /// do not.
    #[test]
    fn a_bad_endpoint_keeps_the_app_logs_and_says_why() {
        let exporter = opentelemetry_sdk::logs::InMemoryLogExporter::default();
        let mut settings = settings(Some("otel.vaam.store"));
        settings.app_logs = Some(AppLogs::new(exporter.clone()));
        let otel = Otel::build(&settings, &Resource::builder().build());
        match otel.status() {
            Status::AppLogs { reason } => {
                assert!(reason.contains("not an absolute http(s) URL"), "{reason}");
            }
            other => panic!("{other:?}"),
        }
        otel.floor.offer(record(Level::WARN, "still here"));
        otel.flush();
        assert_eq!(bodies(&exporter), ["still here"]);
        otel.shutdown();
    }

    /// Building needs no network: an unreachable collector is discovered at
    /// export time, on the export thread, and costs the app nothing.
    #[test]
    fn a_good_endpoint_builds_without_touching_the_network() {
        let otel = Otel::build(
            &settings(Some("http://127.0.0.1:9")),
            &Resource::builder().build(),
        );
        assert!(otel.is_exporting(), "{:?}", otel.status());
        otel.shutdown();
        otel.shutdown();
    }
}
