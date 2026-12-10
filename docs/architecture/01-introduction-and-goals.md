# Introduction and goals

tauri-plugin-otel is OpenTelemetry for Tauri v2. It sends traces and logs over
OTLP/HTTP from the Rust side and from the webview. Both halves report under one
resource and behind one export floor. It exports traces and logs and nothing
else.

## Quality goals

| Priority | Goal                                                                 | Where it is explained                                               |
| -------- | -------------------------------------------------------------------- | ------------------------------------------------------------------- |
| 1        | Never in the functional path: nothing in the plugin can fail the app | [How it works](/concepts/how-it-works#never-in-the-functional-path) |
| 2        | One trace from the page to a Rust command, across the IPC            | [Rust API](/reference/rust#continuing-the-webview-s-trace)          |
| 3        | Volume scales with faults, not with use                              | [Export floor](/concepts/export-floor)                              |
| 4        | Quitting the app is never held up by a quiet collector               | [Solution strategy](./04-solution-strategy#why-shutdown-is-bounded) |

## Stakeholders

| Who                              | What they need                                         |
| -------------------------------- | ------------------------------------------------------ |
| Developers of a Tauri v2 app     | Wire the plugin on both halves, from one release tag   |
| Operators who read the collector | One identity per build, and the context an error needs |

## What it does not do

- **Metrics.** A metric reader exports on a timer whether or not anything
  happened, which on a metered connection is a cost with no event behind it.
  Adding them is a code change and a review, not a flag.
- **Offline buffering.** A batch that cannot be sent is dropped after its
  timeout; nothing is written to disk and replayed. An app that needs its
  logs to survive a week offline gives its own store-and-forward exporter
  with `log_exporter`. The buffer, its schedule and its upload are then the
  app's code, not the plugin's.
- **Configuration from the environment.** `OTEL_EXPORTER_OTLP_ENDPOINT` and
  friends are an operator's knobs on a server. On an end user's machine they
  would be a stranger's, so every setting here is explicit in code.
- **Instrument `invoke` automatically.** Tauri's generated handlers spawn async
  commands onto their own tasks, so a span entered around dispatch would not
  cover the command's work. Continuing a trace is one explicit argument
  instead.
