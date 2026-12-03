# tauri-plugin-otel

OpenTelemetry for Tauri v2. Traces and logs go over OTLP/HTTP from the Rust side
**and** the webview, under one resource and behind one export floor. The page
never talks to the collector: everything leaves through the Rust side's
exporters. It is for Tauri app developers who want one trace from the page to a
Rust command.

## Install

Consumed by git ref, like the organisation's other Tauri plugins. Pin a tag, so
the crate and the JS package always come from the same release.

```toml
# src-tauri/Cargo.toml
[dependencies]
tauri-plugin-otel = { git = "https://github.com/vaam-apps/tauri-otel", tag = "v0.1.2" } # x-release-please-version
```

```jsonc
// package.json
"dependencies": {
  "tauri-plugin-otel-api": "github:vaam-apps/tauri-otel#v0.1.2", // x-release-please-version
  "@opentelemetry/api": "^1.9.0"
}
```

Drop the `x-release-please-version` comments when you copy these lines. They
let this repository's release PRs move both pins together. In an app that runs
release-please too, they would rewrite the pin to the app's own version.

With pnpm 10, allow the package's build script in `pnpm-workspace.yaml`
(`onlyBuiltDependencies: [tauri-plugin-otel-api]`). Then grant `otel:default`
in a capability. The [getting started guide](docs/guide/getting-started.md)
has each step.

## Use it

```rust
tauri::Builder::default()
    .plugin(
        tauri_plugin_otel::Builder::new("my-app", "production")
            .endpoint("https://otel.example.com") // `/v1/traces` and `/v1/logs` are appended
            .build(),
    )
    .run(tauri::generate_context!())
    .expect("error while running tauri application");
```

```ts
import { BatchSpanProcessor, WebTracerProvider } from '@opentelemetry/sdk-trace-web'
import { TauriSpanExporter, captureErrors, log, tracedInvoke } from 'tauri-plugin-otel-api'

const provider = new WebTracerProvider({
  spanProcessors: [new BatchSpanProcessor(new TauriSpanExporter())],
})
provider.register()
captureErrors()

log.info('listing editor opened', { listing: id }) // withheld unless an error follows
await tracedInvoke('save_listing', { draft }) // one trace, page to Rust
```

## How it works

- [Architecture](docs/architecture/README.md): the arc42 of the plugin.
- [How it works](docs/concepts/how-it-works.md): the export path, the wire and the resource.
- [Export floor and breadcrumbs](docs/concepts/export-floor.md): which log records leave, and when.
- [Configuration](docs/guide/configuration.md), [Rust API](docs/reference/rust.md),
  [JavaScript API](docs/reference/javascript.md) and
  [troubleshooting](docs/help/troubleshooting.md).

The same pages are published as a site at
[vaam-apps.github.io/tauri-otel](https://vaam-apps.github.io/tauri-otel/).

An agent skill wires and debugs the plugin:
`npx skills add vaam-apps/tauri-otel --skill tauri-otel`.

## Contributing · Security · License

[Development](docs/help/development.md) · [License](LICENSE) (MIT)
