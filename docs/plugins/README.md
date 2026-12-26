# Plugins

A plugin adds a function to MiViA Desktop without changing the app: a microscope as an image source, an export to a laboratory system, a tool that measures on images. It is a separate, signed Windows program by MiViA that the app starts, calls and stops. Plugins are planned for release 2.1.

![Plugin architecture for MiViA Desktop](../images/plugins.png)

## Where to read on

| You want to | Read |
|---|---|
| Build a first plugin and see it run | [Tutorial](tutorial.md) |
| Solve a task: device, export, measuring, computing, window | [Guide](guide.md) |
| Look up a call, a field, a limit | [Reference](reference.md) |
| Check a `plugin.json` in an editor or a script | [plugin.schema.json](plugin.schema.json) |
| Know the exact types | [Contract](../../crates/plugin/sdk/proto/mivia/plugin/v1) |
| Read working code | [Example plugins](../../crates/plugin/example) |
| Know why it is built this way | ADR [0054](../adr/0054-plugins-are-signed-processes-over-grpc.md), [0055](../adr/0055-plugin-ui-in-its-own-window.md), [0056](../adr/0056-plugins-declare-capabilities-and-get-data-from-the-app.md), [0057](../adr/0057-plugins-provide-parts-and-the-app-draws-them.md) |

## The idea in short

1. A plugin **declares** in `plugin.json` what it needs. The app shows that before installing and refuses every other call.
2. It connects in **four ways**: it reads data of the app, gets events, triggers actions, and offers a part the user can choose, such as an image source.
3. The plugin says **what** it offers, the app **draws** it. The own page of a plugin runs in a separate window without access to the app or the internet.
4. The app **owns all data**. A plugin gets copies and never sees the database, the access key or the path of a folder.
5. Two plugins never talk to each other. A microscope fills a folder, a computing plugin gets the images from the app, so either can be replaced alone.

## State of the work

| Part | State |
|---|---|
| SDK, signed package, read, events, actions, plugin window, series menu entries, Plugins in Settings | done |
| Menu entries for images, folders and reports | the package format has them, the app does not show them yet |
| Contract, checks and example plugins for offers, settings and status | done |
| Settings, status and image sources in the app | done |
| Export, own results and more menu entries in the app | next |
| The other offers in the app | with the first plugin that needs them; until then they may change |
| Results stored on this PC | with computing offline |
| Signing key and a command to pack and sign | missing; without the key the app hides Plugins |

## Shared data

The app owns all data. A plugin never opens the database; it asks for what it needs and gets a copy in the format of the plugin contract.

- The contract has its own model of folders, series, images, results and reports, separate from the database and from the server API. Both can change without breaking plugins.
- Values and names travel in messages. Images and reports travel as files: the inbox of the plugin holds what the app gives it, the outbox what it gives the app.
- Result values come from the server each time a plugin asks, so `results.read` needs a connection. Storing them on this PC is planned for reports without a server.
- A result is an ordered list of values, tables, pictures, charts, raw measurements and remarks. A computing plugin returns it complete: data in the message, pictures as files with size and SHA-256, no links.

### Events are wake-ups

An event says what changed, not the new data; the plugin reads what it needs. The app repeats a finished series until the plugin confirms it, so nothing is lost when the PC was off, the plugin failed or a target system did not answer. The same series can arrive twice, so an export has to accept repeats. Series that were closed before the plugin was installed are not sent.
