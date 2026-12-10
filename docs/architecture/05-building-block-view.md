# Building block view

```mermaid
flowchart LR
    subgraph page["webview · OpenTelemetry-JS"]
        exp["TauriSpanExporter"]
        log["log.* · captureErrors"]
        inv["tracedInvoke"]
    end
    subgraph rust["Rust · tracing"]
        cmd["command(TraceParent)"]
        tl["tracing-opentelemetry"]
        floor["export floor + breadcrumbs"]
        wsp["webview span processor"]
    end
    exp -- "plugin:otel#124;export_spans" --> wsp
    log -- "plugin:otel#124;log" --> floor
    inv -- "traceparent IPC header" --> cmd
    cmd -- spans --> tl
    cmd -- events --> floor
    tl --> col["collector, OTLP/HTTP + gzip"]
    wsp --> col
    floor --> col
    floor -. "log_exporter, when the app gives one" .-> app["the app's own log exporter"]
```

| path                           | what                                                                     |
| ------------------------------ | ------------------------------------------------------------------------ |
| `src/lib.rs`                   | `Builder`, `OtelExt`, setup and the subscriber install                   |
| `src/propagation.rs`           | `TraceParent`: parsing, `parent_of`, the IPC `CommandArg`                |
| `src/floor.rs`, `src/layer.rs` | the export floor, the breadcrumb ring, the `tracing` to log-record layer |
| `src/pipeline.rs`              | exporters, `Status`, bounded flush and shutdown                          |
| `src/webview.rs`               | the page's spans and records, re-exported with their own ids             |
| `guest-js/`                    | the TypeScript package: `exporter`, `log`, `propagation`, `wire`         |
| `permissions/default.toml`     | `otel:default`                                                           |
| `tests/end_to_end.rs`          | a mock app through the real ACL into a loopback OTLP receiver            |
| `tests/app_log_exporter.rs`    | a mock app whose log records go to an exporter of its own                |
| `fixtures/wire-span.json`      | the wire span both the Rust and TypeScript suites read                   |
| `skills/tauri-otel/SKILL.md`   | the agent skill for wiring and debugging the plugin                      |
| `docs/`                        | this site                                                                |
