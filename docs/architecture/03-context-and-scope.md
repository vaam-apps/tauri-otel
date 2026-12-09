# Context and scope

The plugin runs inside one Tauri v2 app. Its only outside partner is the
OpenTelemetry collector the app names with `endpoint`.

```mermaid
flowchart LR
  dev["App developer<br/>[Person]<br/>Wires the plugin in code"]
  app["Tauri v2 app<br/>[Software system]<br/>Rust side and webview, with the plugin"]
  col["OpenTelemetry collector<br/>[External system]<br/>Receives traces and logs"]
  dev -->|Registers the plugin, grants otel:default| app
  app -->|Posts spans and log records, OTLP/HTTP, protobuf, gzip| col
```

## What crosses each boundary

| Boundary                            | What crosses it                                                                                            | Source                                                                    |
| ----------------------------------- | ---------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------- |
| Webview to Rust, over the Tauri IPC | The `log` and `export_spans` commands, and the `traceparent` IPC header of a `tracedInvoke` call           | [Permissions](/guide/permissions), [How it works](/concepts/how-it-works) |
| Rust to the collector               | Three pipelines posted to `<endpoint>/v1/traces` and `<endpoint>/v1/logs`, with any configured `header`    | [How it works](/concepts/how-it-works#what-goes-over-the-wire)            |
| Rust to the app's own log exporter  | The log records that pass the floor, when the app gave `log_exporter`; they then never reach the collector | [Configuration](/guide/configuration#log-exporter-exporter)               |
| TLS to the collector                | The bundled Mozilla roots (`webpki-roots`); a private CA is not trusted                                    | [Solution strategy](./04-solution-strategy#why-tls-uses-bundled-roots)    |

## Out of scope

Metrics, offline buffering and configuration from `OTEL_*` environment
variables: see [what it does not do](./01-introduction-and-goals#what-it-does-not-do).
