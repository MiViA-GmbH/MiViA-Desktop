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

`crates/plugin/example` holds four small plugins:

| Plugin | Shows |
|---|---|
| `src/main.rs` | A window, reading app data, saving an image, exporting a finished series, a menu command |
| `src/microscope` | An image source with settings, a password and a status |
| `src/compute` | Computing in place of the MiViA server, and a report |
| `src/tools` | File format, image check, image data, extra results, export, details |

The app can run the first one today. The others work in the tests (`tests/points.rs`) until the app supports their offers, see [the state of the work](../../../docs/plugins.md#state-of-the-work).

## What a plugin can do

| Part of the `Plugin` trait | When the app calls it |
|---|---|
| `call` | The window of the plugin asks for something |
| `event` | Something changed in the app; `Ok` confirms it, an error makes the app send it again |
| `command` | The user picked a menu entry of the plugin |
| `check_settings` | The user saves the settings; name the wrong fields |
| `start_source`, `stop_source` | An image source is switched on or off |
| `convert_image`, `check_image`, `describe_image` | A new image or file arrives |
| `get_compute_state`, `list_compute_models`, `start_job`, `get_jobs`, `get_job_result`, `end_job` | The plugin computes in place of the server |
| `extend_result`, `build_report`, `export_series`, `get_details` | A result, report, export or detail is needed |

Every function has a default, so write only those your plugin offers.

Calls to the app are methods of `session.app`, one for each `rpc` of the `App` service. Each needs a capability, see `src/capability.rs`. Without it the call fails with `AppError::NotAllowed`.

## What a plugin gets

`run` hands your code a `Session`:

| Field | Meaning |
|---|---|
| `app` | Calls to the app |
| `data_dir` | Where the plugin keeps its own files |
| `staging_dir` | Where files are exchanged: images for `save_image`, copies from `copy_report` and `get_results` |
| `language` | Language of the app, `en` or `de` |

## Settings

Declare fields in `settings` of `plugin.json`. The app draws the form and keeps the values. Read them with `app.get_settings`, passwords one by one with `app.get_secret`, and save your own values with `app.save_settings`. The event `OwnSettingsChanged` tells you that the user changed something.

Kinds of fields: `text`, `number`, `password`, `choice`, `switch`, `folder`.

## Computing

- `start_job` can arrive twice with the same `job_id`. Compute it once.
- Keep a result until `end_job`, also over a restart. The app calls it after the result is stored or the job is no longer needed.
- Return everything: data in `Result`, pictures as files in `staging_dir`, listed with `staged_file`. The app refuses a result with a missing or changed file.

## Package

A plugin is installed from one `.mivia-plugin` file: a ZIP archive with `plugin.json`, its signature and the files of the plugin. `crates/plugin/example/plugin.json` is an example.

| Field | Meaning |
|---|---|
| `id`, `name`, `version` | Lowercase id, name shown to the user, semantic version |
| `sdk` | Lowest SDK version the plugin needs, a whole number |
| `exe` | Program in the top folder |
| `window` | Start page of the plugin window, optional |
| `capabilities` | What the plugin needs |
| `background` | Events that may start the plugin; for now only `series.finished` |
| `commands` | Menu entries for a folder, series, image or report |
| `settings` | Fields of the settings form |
| `provides` | Offers: `point`, `id`, `title`, optional `icon` and `options`; `extensions` for a file format |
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

## Versions

The SDK version is a whole number, `SDK_VERSION` in `src/start.rs`. An app contains one SDK version and names the oldest one it still supports. It runs a plugin only when the `sdk` number of the plugin lies between them, and checks this before installing and before each start:

| Plugin | App with SDK 1 | App with SDK 3 | App with SDK 9 that supports 4 and later |
|---|---|---|---|
| `"sdk": 2` | needs a newer app | works | needs a newer plugin |

- Set `sdk` to the lowest version that has everything your plugin uses, and test the plugin with it.
- `session.sdk` is the version of the running app. Use it to switch off what an older app cannot do.
- Every change of the contract raises the number by one. The oldest supported version changes only when something is removed.

## Contract

The files in `proto/mivia/plugin/v1` are the whole contract, `plugin.proto` is the start. From release 2.1 on we only add calls and fields within `v1`; `promised.txt` lists what stays, and a test fails when the contract changes without a new version. A plugin in another language can use this file directly: it reads one JSON line from stdin (`Start` in `src/start.rs`), opens both pipes, serves `Plugin` on the first and calls `App` on the second.

Licensed under the Apache License 2.0.
