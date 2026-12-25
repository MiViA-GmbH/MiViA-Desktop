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

`crates/plugin/example` is a complete plugin. It reads app data, saves a test image to a watched folder and exports the results of a finished series to a CSV file, by itself or from a menu command.

## What a plugin can do

| Part of the `Plugin` trait | When the app calls it |
|---|---|
| `call` | The window of the plugin asks for something |
| `event` | Something changed in the app; `Ok` confirms it, an error makes the app send it again |
| `command` | The user picked a menu entry of the plugin |

Calls to the app are methods of `session.app`, one for each `rpc` of the `App` service. Each needs a capability, see `src/capability.rs`. Without it the call fails with `AppError::NotAllowed`.

## What a plugin gets

`run` hands your code a `Session`:

| Field | Meaning |
|---|---|
| `app` | Calls to the app |
| `data_dir` | Where the plugin keeps its own files |
| `staging_dir` | Where files are exchanged: images for `save_image`, copies from `copy_report` and `get_results` |
| `language` | Language of the app, `en` or `de` |

## Package

A plugin is installed from one `.mivia-plugin` file: a ZIP archive with `plugin.json`, its signature and the files of the plugin. `crates/plugin/example/plugin.json` is an example.

| Field | Meaning |
|---|---|
| `id`, `name`, `version` | Lowercase id, name shown to the user, semantic version |
| `protocol` | Version of the plugin contract, `1` |
| `exe` | Program in the top folder |
| `window` | Start page of the plugin window, optional |
| `capabilities` | What the plugin needs |
| `background` | Events that may start the plugin; for now only `series.finished` |
| `commands` | Menu entries for a folder, series, image or report |
| `files` | Every file with its SHA-256; packing fills in the sums |

The window calls its plugin with `window.__TAURI_INTERNALS__.invoke('plugin_call', { method, payload })`, see `ui/index.js` of the example. It has no access to the internet or to the app.

To try a package in a debug build, pack it with the test key (`cargo run -p mivia-plugin-example --example pack -- <folder> <package>`) and start the app with `MIVIA_PLUGIN_KEY` set to that public key.

File names are lowercase ASCII. The app checks the signature and every file before each start and refuses a plugin with an unknown file in its folder, so write to `data_dir`, never next to the program.

## Rules

- `call` can run several times at once. Protect shared state, for example the connection to a device.
- When the app cancels a call, its future is dropped. Leave devices in a safe state.
- `run` returns when the app stops the plugin. Close devices after it returns; the app ends the process after 5 seconds.
- One message can hold 64 MB. Pass images and other large data as files in `staging_dir`.
- Write log lines to stderr, the app adds them to its log. Never log secrets or personal data.
- A plugin started by hand ends with an error, because it gets its connection from the app.

## Contract

`proto/mivia/plugin/v1/plugin.proto` is the whole contract. Within `v1` we only add calls and fields. A plugin in another language can use this file directly: it reads one JSON line from stdin (`Start` in `src/start.rs`), opens both pipes, serves `Plugin` on the first and calls `App` on the second.

Licensed under the Apache License 2.0.
