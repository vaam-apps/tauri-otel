# Introduction and goals

## What it does not do

- **Metrics.** A metric reader exports on a timer whether or not anything
  happened, which on a metered connection is a cost with no event behind it.
  Adding them is a code change and a review, not a flag.
- **Offline buffering.** A batch that cannot be sent is dropped after its
  timeout; nothing is written to disk and replayed. An app that needs its
  telemetry to survive a week offline needs a store-and-forward exporter,
  which this is not.
- **Configuration from the environment.** `OTEL_EXPORTER_OTLP_ENDPOINT` and
  friends are an operator's knobs on a server. On an end user's machine they
  would be a stranger's, so every setting here is explicit in code.
- **Instrument `invoke` automatically.** Tauri's generated handlers spawn async
  commands onto their own tasks, so a span entered around dispatch would not
  cover the command's work. Continuing a trace is one explicit argument
  instead.
