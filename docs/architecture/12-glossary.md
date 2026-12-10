# Glossary

| Term            | Meaning                                                                                          |
| --------------- | ------------------------------------------------------------------------------------------------ |
| Breadcrumbs     | One extra log record sent just before an `ERROR`, carrying the withheld records as lines         |
| Collector       | The OpenTelemetry collector at `endpoint`; it receives OTLP/HTTP                                 |
| Export floor    | The least severe log level exported on its own; `WARN` by default                                |
| Local only      | `Status::LocalOnly`: nothing leaves the process, with the reason                                 |
| App logs        | `Status::AppLogs`: log records go to the app's own exporter, spans stay local, with the reason   |
| Page            | The webview's JavaScript, using the package `tauri-plugin-otel-api`                              |
| Resource        | The attributes every span and log record carries: `service.name`, `service.version` and the rest |
| `TraceParent`   | The command argument that reads the `traceparent` IPC header and continues the page's trace      |
| Webview span    | A finished span from the page's `TauriSpanExporter`, exported with its own ids                   |
| Withheld record | A log record below the floor, kept in the ring and sent only with a later `ERROR`                |
