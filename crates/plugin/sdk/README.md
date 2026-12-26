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

The documentation is in [docs/plugins](../../../docs/plugins):

- [Tutorial](../../../docs/plugins/tutorial.md): a first plugin, step by step
- [Guide](../../../docs/plugins/guide.md): devices, exports, measuring, computing, the window
- [Reference](../../../docs/plugins/reference.md): every call, event, field and limit

`crates/plugin/example` holds four small plugins:

| Plugin | Shows |
|---|---|
| `src/main.rs` | A window, reading app data, saving an image, exporting a finished series, opening its window with an image from the menu of a series |
| `src/microscope` | An image source with settings, a password and a status |
| `src/compute` | Computing in place of the MiViA server, and a report |
| `src/tools` | File format, export, measuring an original image and saving its own result |

`src/stubborn` is no example: it hangs and leaves processes behind, to test how the app copes. The app can run the first one and the microscope today; the others work in `tests/points.rs` until the app supports their offers.

## Contract

The files in `proto/mivia/plugin/v1` are the whole contract, `plugin.proto` is the start. A capability is binding from the first released app that supports it; until then its calls may change. After that we only add calls and fields. `promised.txt` lists what stays, and a test fails when the contract changes without a new version. A plugin in another language can use this file directly: it reads one JSON line from stdin (`Start` in `src/start.rs`), opens both pipes, serves `Plugin` on the first and calls `App` on the second.

Licensed under the Apache License 2.0.
