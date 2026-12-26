# Plugin guide

How to solve the usual tasks. New to plugins? Start with the [tutorial](tutorial.md). All calls and fields are in the [reference](reference.md).

## Which parts do I need?

| Task | Declare | Write | Example |
|---|---|---|---|
| Bring in images from a device | `source.provide`, `status.show` | `start_source`, `stop_source`, `check_settings` | `src/microscope` |
| Do something after a series is finished | `series.read`, `results.read`, `"background": ["series.finished"]` | `event` | `src/main.rs` |
| Add an entry to the menu of a series | `ui.command` | `command` | `src/main.rs` |
| Measure on images in an own window | `images.read`, `results.read`, `ui.window`, `ui.command`, `app.open`, later `results.save` | `command`, `call`, a page | `src/main.rs`, `src/tools` |
| Pass on series with a visible state (not in the app yet) | `export.provide`, `series.read`, `results.read` | `export_series` | `src/tools` |
| Compute without the server (not in the app yet) | `compute.provide`, `settings.own` | six job functions | `src/compute` |

Every function of the `Plugin` trait has a default, so write only those you need.

## The session

`run` hands your code a `Session` with `app` (calls to the app), `data_dir`, `inbox_dir`, `outbox_dir`, `language` (when the plugin started) and `sdk` (version of the running app).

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

Today this holds for image sources. For the other offers it is what the app will do.

## Settings

Declare fields in `settings` of `plugin.json`. The app draws the form and keeps the values. Read them with `app.get_settings`, passwords one by one with `app.get_secret`, and save your own values with `app.save_settings`. Fields of a single device, such as its address and password, belong in the `options` of its offer: the app asks for them when a source is added, so one plugin can run several devices. The event `OwnSettingsChanged` tells you that the user changed something.

Kinds of fields: `text`, `number`, `password`, `choice`, `switch`, `folder`.

## Image sources

The user adds a source on the page for adding a folder and picks the folder for its images. The app then calls `start_source` and keeps the plugin running as long as the folder is active; pausing the folder calls `stop_source`.

- `start_source` connects and returns, images are taken in the background. If it fails, the kind of the problem decides whether the app tries again or waits for new settings.
- Hand over each image with `app.add_source_image`. `app.finish_source_series` closes the series after the app has seen all of them.
- Changed options stop and start the source. If the plugin ends by itself, the app shows it and starts the source again.
- The scale of an image can be handed over, but the app does not use it yet.

A minimal source:

```rust
async fn start_source(&self, request: StartSourceRequest) -> Result<StartSourceResponse, CallError> {
    let device = Device::connect(&request.options, &request.secrets).await
        .map_err(|error| CallError::failed(ProblemKind::Connection, error.to_string()))?;
    self.running.lock().insert(request.source_id.clone(), tokio::spawn(take_images(device, request.source_id)));
    Ok(StartSourceResponse {})
}
```

## Finished series

With `"background": ["series.finished"]` the app starts the plugin after a series is finished and calls `event`.

- `Ok` confirms the series. After an error the app sends it again, about every 5 minutes.
- The same series can arrive twice, so look up whether you already handled it.
- Series that were finished before the plugin was installed are not sent.
- A result can be gone from the server: skip an image when `get_results` answers `NotFound`, otherwise the series is sent for ever.
- With pictures `get_results` answers `Offline` when one could not be loaded: return an error and the series comes again. A picture the server no longer has is left out.
- After 10 minutes without an answer the app ends the plugin.

## Computing

- `start_job` can arrive twice with the same `job_id`. Compute it once.
- Keep a result until `end_job`, also over a restart. The app calls it after the result is stored or the job is no longer needed.
- `start_job` only takes the job in. Compute after you answered.
- Return everything: data in `ImageResult`, pictures as files in `outbox_dir`, listed with `staged_file`. The app refuses a result with a missing or changed file.

## Own results

`app.save_result` adds a result to an image or a series, for example a measurement with a verdict. The `name` identifies it: saving again under the same name replaces it, `app.remove_result` removes it. It is shown in the app, not in the reports of the server.

Parts of a result with the same `row` number are shown next to each other.

## The window

The window calls its plugin with `window.__TAURI_INTERNALS__.invoke('plugin_call', { method, payload })`, see `ui/index.js` of the example. It has no access to the internet or to the app.

- `app.send_to_window` reaches the page as the event `plugin-message` with `detail.name` and `detail.payload`.
- The page reads files of its plugin from `/own/files/`, `/own/inbox/` and `/own/outbox/`, also in parts with a `Range` header. Scripts from there are not run.
- The text a menu command returns is shown to the user. Leave it empty when there is nothing to say.
- To open the window with an image, let a menu command keep the choice, open the window with `app.open` (capability `app.open`) and send a message; the page asks for the choice when it loads. See `show` in the example.
- WebGPU, workers and storage of the browser work.

## Rules that prevent trouble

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

## Package and signature

A plugin is one `.mivia-plugin` file: a ZIP archive with `plugin.json`, its signature and the files. Only MiViA can sign a plugin that release versions of the app accept. For your own tests use the test key, see the [tutorial](tutorial.md#5-install-and-try-it).

File names are lowercase ASCII. The app checks the signature and every file before each start and refuses a plugin with an unknown file in its folder, so write to `data_dir`, never next to the program.

Updating keeps the settings. Removing the plugin deletes its settings and secrets, files in `data_dir` stay.

## When something does not work

| What you see | Usual cause |
|---|---|
| "This plugin needs a newer MiViA Desktop" | `sdk` is too high, a capability is not supported yet, or `plugin.json` has an unknown field, often a typo |
| "This file is not a plugin by MiViA" | Signed with another key than the app expects; in a debug build set `MIVIA_PLUGIN_KEY` |
| "This file is not a valid plugin" | A rule for `plugin.json` is broken: compare with [plugin.schema.json](plugin.schema.json) |
| "The files of this plugin were changed" | A file next to the program was added or changed, often by the plugin itself |
| "The plugin could not be started" | It ended or did not connect within 15 seconds; look for `plugin.output` in the log of the app |
| `NotAllowed` in the plugin | The capability is missing in `plugin.json` |
| A source stays stopped after a wrong password | It waits for new settings: change them in the settings of the folder |
| No Plugins section in Settings | The app has no key for plugins |
