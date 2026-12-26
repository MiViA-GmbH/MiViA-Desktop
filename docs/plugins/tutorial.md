# Your first plugin

You build a plugin with a window that lists the watched folders, and an entry in the menu of a series that says how many images it has. It takes about 80 lines.

## 1. What you need

- Windows 11
- A clone of this repository that runs: follow [Building](../../README.md#building) once
- Your own folder for the plugin, outside of the repository

The steps use PowerShell. `<repo>` is the folder of the clone, `<plugin>` the folder of your plugin. Copy the pinned Rust version first, the SDK needs it:

```powershell
Copy-Item <repo>\rust-toolchain.toml <plugin>\
```

## 2. The program

`Cargo.toml`:

```toml
[package]
name = "hello-plugin"
version = "1.0.0"
edition = "2024"

[dependencies]
mivia-plugin-sdk = { path = "<repo>/crates/plugin/sdk" }
serde_json = "1"
tokio = { version = "1", features = ["macros", "rt"] }
```

Outside of a clone use `git = "https://github.com/MiViA-GmbH/MiViA-Desktop", tag = "<release>"` instead of `path`.

`src/main.rs`:

```rust
use mivia_plugin_sdk::v1::target::Target as On;
use mivia_plugin_sdk::v1::{
    GetSeriesRequest, ListFoldersRequest, NotifyRequest, RunCommandResponse, Target, Text,
};
use mivia_plugin_sdk::{CallError, Plugin, RunError, Session, run};
use serde_json::{Value, json};

struct Hello(Session);

impl Plugin for Hello {
    async fn call(&self, method: &str, _payload: Value) -> Result<Value, CallError> {
        match method {
            "folders" => {
                let answer = self.0.app.list_folders(ListFoldersRequest {}).await?;
                let names: Vec<String> = answer.folders.into_iter().map(|folder| folder.name).collect();
                Ok(json!(names))
            }
            _ => Err(CallError::UnknownMethod),
        }
    }

    async fn command(&self, command: &str, target: Target) -> Result<RunCommandResponse, CallError> {
        let ("count", Some(On::SeriesId(series_id))) = (command, target.target) else {
            return Err(CallError::UnknownMethod);
        };
        let answer = self.0.app.get_series(GetSeriesRequest { series_id }).await?;
        let count = answer.images.len();
        let notice = NotifyRequest {
            title: Some("Hello plugin".into()),
            text: Some(Text::new(
                format!("The series has {count} images."),
                format!("Die Serie hat {count} Bilder."),
            )),
            ..Default::default()
        };
        self.0.app.notify(notice).await?;
        Ok(RunCommandResponse::default())
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), RunError> {
    run(Hello).await
}
```

`call` answers the window, `command` a menu entry. `?` turns an error of the app into one the user sees.

## 3. The window

`package/ui/index.html`:

```html
<!doctype html>
<html lang="en">
	<head>
		<meta charset="utf-8" />
		<title>Hello plugin</title>
		<script type="module" src="index.js"></script>
	</head>
	<body>
		<h1>Watched folders</h1>
		<ul id="folders"></ul>
	</body>
</html>
```

`package/ui/index.js`:

```js
const call = (method, payload = null) => window.__TAURI_INTERNALS__.invoke('plugin_call', { method, payload });

const names = await call('folders');
const list = document.querySelector('#folders');
list.replaceChildren(...names.map((name) => Object.assign(document.createElement('li'), { textContent: name })));
```

A script has to be a file of its own: the window does not run code inside the page and loads nothing from the internet.

## 4. The manifest

`package/plugin.json`:

```json
{
	"id": "hello",
	"name": "Hello plugin",
	"version": "1.0.0",
	"sdk": 1,
	"exe": "hello-plugin.exe",
	"window": "ui/index.html",
	"capabilities": ["folders.read", "series.read", "app.notify", "ui.window", "ui.command"],
	"commands": [{ "id": "count", "target": "series", "title": { "en": "Count images", "de": "Bilder zählen" } }],
	"files": { "hello-plugin.exe": "", "ui/index.html": "", "ui/index.js": "" }
}
```

Each capability belongs to something the program does. Leave one out and that call fails with `NotAllowed`.

## 5. Install and try it

Build the plugin and put the program next to `plugin.json`:

```powershell
cargo build --release
Copy-Item target\release\hello-plugin.exe package\
```

In the clone, pack it with the test key. The command prints the key the app needs:

```powershell
cd <repo>
cargo run -p mivia-plugin-example --example pack -- <plugin>\package <plugin>\hello.mivia-plugin
```

Start a development version of the app with that key:

```powershell
$env:MIVIA_PLUGIN_KEY = '<the printed key>'
pnpm tauri dev
```

Then in the app:

1. **Settings, Plugins, Install from file**: choose `hello.mivia-plugin`. The dialog lists what the plugin can do.
2. **Open**: the window lists your watched folders.
3. **History**, menu of a series, **Count images**: a notification tells you the number.

The test key works only in development versions. Release versions accept only plugins signed by MiViA.

## 6. Change it

After a change build, copy, pack and install again; the app replaces the old version and keeps its settings. To go on:

- keep an address or a password: [Settings](guide.md#settings)
- bring in images from a device: [Image sources](guide.md#image-sources)
- do something after every series: [Finished series](guide.md#finished-series)
- see what went wrong: [When something does not work](guide.md#when-something-does-not-work)
