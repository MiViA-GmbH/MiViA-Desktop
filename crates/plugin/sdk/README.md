# MiViA plugin SDK

Build a plugin for MiViA Desktop: a separate Windows program that the app starts, calls and stops.

## A plugin in one file

```toml
[dependencies]
mivia-plugin-sdk = { git = "https://github.com/MiViA-GmbH/MiViA-Desktop", tag = "<release>" }
serde_json = "1"
tokio = { version = "1", features = ["macros", "rt"] }
```

```rust
use mivia_plugin_sdk::{CallError, Plugin, RunError, Session, run};
use serde_json::{Value, json};

struct Hello(Session);

impl Plugin for Hello {
    async fn call(&self, method: &str, _payload: Value) -> Result<Value, CallError> {
        match method {
            "language" => Ok(json!(self.0.language)),
            _ => Err(CallError::UnknownMethod),
        }
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), RunError> {
    run(Hello).await
}
```

`crates/plugin/example` is a complete plugin that takes a test image and saves it to a watched folder.

## What a plugin gets

`run` hands your code a `Session`:

| Field | Meaning |
|---|---|
| `app` | Calls to the app: `folders()` lists the watched folders, `save_image()` puts an image into one |
| `data_dir` | Where the plugin keeps its own files |
| `staging_dir` | Where it writes an image before `save_image()` |
| `language` | Language of the app, `en` or `de` |

## Rules

- `call` can run several times at once. Protect shared state, for example the connection to a device.
- When the app cancels a call, its future is dropped. Leave devices in a safe state.
- `run` returns when the app stops the plugin. Close devices after it returns; the app ends the process after 5 seconds.
- Write log lines to stderr, the app adds them to its log. Never log secrets or personal data.
- A plugin started by hand ends with an error, because it gets its connection from the app.

## Contract

`proto/mivia/plugin/v1/plugin.proto` is the whole contract. Within `v1` we only add calls and fields. A plugin in another language can use this file directly: it reads one JSON line from stdin (`Start` in `src/start.rs`), opens both pipes, serves `Plugin` on the first and calls `App` on the second.

Licensed under the Apache License 2.0.
