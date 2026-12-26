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
| `src/main.rs` | A window, reading app data, saving an image, exporting a finished series, opening its window with an image from the menu of a series |
| `src/microscope` | An image source with settings, a password and a status |
| `src/compute` | Computing in place of the MiViA server, and a report |
| `src/tools` | File format, export, measuring an original image and saving its own result |

`src/stubborn` is no example: it hangs and leaves processes behind, to test how the app copes.

The app can run the first one and the microscope today. The others work in the tests (`tests/points.rs`) until the app supports their offers, see [the state of the work](../../../docs/plugins.md#state-of-the-work).

## What a plugin can do

| Part of the `Plugin` trait | When the app calls it |
|---|---|
| `call` | The window of the plugin asks for something |
| `event` | Something changed in the app; `Ok` confirms it, an error makes the app send it again |
| `command` | The user picked a menu entry of the plugin |
| `check_settings` | The user saves the settings; name the wrong fields |
| `start_source`, `stop_source` | An image source is switched on or off |
| `convert_image` | A file arrives that the app cannot read |
| `get_compute_state`, `list_compute_models`, `start_job`, `get_jobs`, `get_job_result`, `end_job` | The plugin computes in place of the server |
| `build_report`, `export_series` | The user wants a report or a finished series is passed on |

Every function has a default, so write only those your plugin offers.

Calls to the app are methods of `session.app`, one for each `rpc` of the `App` service. Each needs a capability, see `src/capability.rs`. Without it the call fails with `AppError::NotAllowed`.

## What a plugin gets

`run` hands your code a `Session`:

| Field | Meaning |
|---|---|
| `app` | Calls to the app |
| `data_dir` | Where the plugin keeps its own files |
| `inbox_dir` | Files from the app, see below |
| `outbox_dir` | Files for the app, see below |
| `language` | Language of the app when the plugin started, `en` or `de` |
| `sdk` | SDK version of the app |

## Files

Images and other large data travel as files, messages only name them.

- **Inbox:** the app writes, you read. A file that comes with a call is there until the call ends; one you asked for stays until you delete it. The app empties the inbox at every start of the plugin.
- **Outbox:** you write, the app reads and deletes the file after it was taken over. The outbox survives a restart, so send what is left in it again.
- Your own data belongs in `data_dir`. It is also the working folder of the program.

## Texts

Texts for the user are a `Text` with English and German; without German the app shows English. Texts from the app hold its current language in both fields.

## Problems

Answer with `CallError::failed(kind, text)`. The kind tells the app what to do:

| Kind | What the app does |
|---|---|
| `Connection`, `Resources` | Tries again by itself, less and less often, at most once an hour |
| `SignIn`, `License`, `Settings` | Stops the work and shows the user where to fix it |
| `Image`, `Model` | Gives up this image and goes on |
| `Other` | Shows the text and lets the user try again |

Calls to the app fail with an `AppError`; `Offline` is worth another try. `?` turns it and an `io::Error` into a `CallError`.

## Settings

Declare fields in `settings` of `plugin.json`. The app draws the form and keeps the values. Read them with `app.get_settings`, passwords one by one with `app.get_secret`, and save your own values with `app.save_settings`. Fields of a single device, such as its address and password, belong in the `options` of its offer: the app asks for them when a source is added, so one plugin can run several devices. The event `OwnSettingsChanged` tells you that the user changed something.

Kinds of fields: `text`, `number`, `password`, `choice`, `switch`, `folder`.

## Image sources

The user adds a source on the page for adding a folder and picks the folder for its images. The app then calls `start_source` and keeps the plugin running as long as the folder is active; pausing the folder calls `stop_source`.

- `start_source` connects and returns, images are taken in the background. If it fails, the kind of the problem decides whether the app tries again or waits for new settings.
- Hand over each image with `app.add_source_image`. `app.finish_source_series` closes the series after the app has seen all of them.
- Changed options stop and start the source. If the plugin ends by itself, the app shows it and starts the source again.
- The scale of an image can be handed over, but the app does not use it yet.

## Computing

- `start_job` can arrive twice with the same `job_id`. Compute it once.
- Keep a result until `end_job`, also over a restart. The app calls it after the result is stored or the job is no longer needed.
- `start_job` only takes the job in. Compute after you answered.
- Return everything: data in `ImageResult`, pictures as files in `outbox_dir`, listed with `staged_file`. The app refuses a result with a missing or changed file.

## Own results

`app.save_result` adds a result to an image or a series, for example a measurement with a verdict. The `name` identifies it: saving again under the same name replaces it, `app.remove_result` removes it. It is shown in the app, not in the reports of the server.

`app.get_results` with pictures fails with `AppError::Offline` when a picture could not be loaded; ask again later. A picture the server no longer has is left out, and `AppError::NotFound` means that the whole result is gone.

Parts of a result with the same `row` number are shown next to each other.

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

### The window

The window calls its plugin with `window.__TAURI_INTERNALS__.invoke('plugin_call', { method, payload })`, see `ui/index.js` of the example. It has no access to the internet or to the app.

- `app.send_to_window` reaches the page as the event `plugin-message` with `detail.name` and `detail.payload`.
- The page reads files of its plugin from `/own/files/`, `/own/inbox/` and `/own/outbox/`, also in parts with a `Range` header. Scripts from there are not run.
- A click on a notification opens its `target`. `shown` in the answer is false when the user turned notifications off in Windows.
- To open the window with an image, let a menu command keep the choice, open the window with `app.open` (capability `app.open`) and send a message; the page asks for the choice when it loads. See `show` in the example.
- WebGPU, workers and storage of the browser work.

To try a package in a debug build, pack it with the test key (`cargo run -p mivia-plugin-example --example pack -- <folder> <package>`) and start the app with `MIVIA_PLUGIN_KEY` set to that public key.

File names are lowercase ASCII. The app checks the signature and every file before each start and refuses a plugin with an unknown file in its folder, so write to `data_dir`, never next to the program.

## Rules

- `call` can run several times at once. Protect shared state, for example the connection to a device.
- When the app cancels a call, its future is dropped. Leave devices in a safe state.
- Answer `start_source` and `check_settings` within a minute and `stop_source` within 10 seconds. A plugin that hangs is ended when the user removes or updates it.
- `run` returns when the app stops the plugin. Close devices after it returns; the app ends the process after 5 seconds.
- One message can hold 64 MB. Pass images and other large data as files.
- Write log lines to stderr, the app adds them to its log. Never log secrets or personal data.
- A plugin started by hand ends with an error, because it gets its connection from the app.

## Versions

The SDK version is a whole number, `SDK_VERSION` in `src/start.rs`. An app contains one SDK version and names the oldest one it still supports. It runs a plugin only when the `sdk` number of the plugin lies between them, and checks this before installing and before each start:

| Plugin | App with SDK 1 | App with SDK 3 | App with SDK 9 that supports 4 and later |
|---|---|---|---|
| `"sdk": 2` | needs a newer app | works | needs a newer plugin |

- Set `sdk` to the lowest version that has everything your plugin uses, and test the plugin with it.
- `session.sdk` is the version of the running app. Use it to switch off what an older app cannot do.
- Every released change of the contract raises the number by one. The oldest supported version changes only when something is removed.

## Contract

The files in `proto/mivia/plugin/v1` are the whole contract, `plugin.proto` is the start. A capability is binding from the first released app that supports it; until then its calls may change. After that we only add calls and fields. `promised.txt` lists what stays, and a test fails when the contract changes without a new version. A plugin in another language can use this file directly: it reads one JSON line from stdin (`Start` in `src/start.rs`), opens both pipes, serves `Plugin` on the first and calls `App` on the second.

Licensed under the Apache License 2.0.
