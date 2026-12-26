# A plugin shows its UI in its own window with one command

A plugin UI is a web page in a separate window labelled `plugin-<id>`. Rust serves the page from the installed plugin through one URL scheme, checks the hash of each file against the signed manifest, picks the plugin from the window label and sends a content security policy set by the app. Each plugin has its own WebView2 profile. The window has one capability with one command, `plugin_call`, and Rust finds the target plugin from the window label, never from an argument.

Tauri treats every page from a registered scheme as local, so the capability bound to the window label is what keeps app commands away from a plugin page.

A prototype with two plugin windows on Tauri 2.12.1 and WebView2 confirmed that a plugin page reaches its own command, while app commands, events, opening windows, the internet, images of the app, files of the other plugin, `eval` and navigation to the app are all blocked.

## Considered Options

- An iframe in the main window: it needs `frame-src` opened in the policy of the app and lives under the `main` label, which holds all app commands.
- A child webview in the main window: `Window::add_child` is behind Tauri's `unstable` feature and has open rendering bugs.
- UI drawn by the plugin process itself: every plugin would bring its own toolkit and look.

## Consequences

- A plugin does not look embedded in the app; the main window only offers a way to open it.
- ADR 0048 holds for plugins too: the page passes ids, and the app opens file and folder pickers.
- The page cannot reach the network. The plugin process does that.
- The page can read the files of its own plugin through the same scheme, so large images need no JSON. Only images keep their type; everything else is plain data, so an unsigned script is not run. A trial in the real app loaded an image of 192 megapixels and used WebGPU and a worker.
- The scripts of a plugin page can be read by anyone who has the package.
- One scheme for all plugins means a new plugin opens without a restart. Its own profile keeps stored browser data apart and costs one more WebView2 process group while the window is open.
