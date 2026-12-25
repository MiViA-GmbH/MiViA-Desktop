# Plugins

A plugin adds a function to MiViA Desktop without changing the app. It is a separate, signed Windows program by MiViA that the app starts, calls and stops. Plugins are planned for release 2.1.

![Where plugins connect to MiViA Desktop](images/plugins.png)

The SDK is meant to be flexible: a plugin can connect in every place where it makes sense, and it can read what the app knows. The places below follow from four general ways to connect, not from single plugins.

## Four ways to connect

| Way | What it gives a plugin | Inside the app |
|---|---|---|
| **Read** | Data of the app, asked for at any time | The queries the app window uses |
| **Events** | A wake-up when something changes, also with the plugin window closed | The change feed (ADR 0006) |
| **Actions** | Doing what a user can do | The use cases behind the buttons |
| **Steps** | Taking over or adding a step in the way of an image | A port with a second implementation |

The first three reuse what the app already has, so they are broad from the start. A step changes how images are processed, so steps are added one by one, each with its own tests.

### Read

| Capability | Data |
|---|---|
| `app.read` | App version, language, theme, connection state and why work waits (offline, license, access key) |
| `account.read` | Account name, server address, license state and remaining images |
| `folders.read` | Watched folders: name, paused or missing, model set, open series |
| `models.read` | Models and customizations the account can use |
| `series.read` | Series and their images with states, report states, history |
| `results.read` | Values with units and result pictures |
| `reports.read` | Saved report files |

### Events

`folder.changed`, `series.opened`, `image.added`, `image.finished`, `series.finished`, `report.saved`, `attention.needed`, `connection.changed`, `models.changed`, `settings.changed`.

An event needs the capability that covers its data, for example `series.finished` needs `series.read`. The plugin also declares which events may start it in the background; the others reach it only while it runs.

### Actions

| Capability | Actions |
|---|---|
| `images.save` | Save an image to a watched folder |
| `images.analyze` | Analyze single images with chosen models |
| `series.control` | Finish a series, analyze again |
| `reports.create` | Create a report from chosen series |
| `folders.control` | Pause and resume a watched folder |
| `app.notify` | Show a Windows notification |
| `app.open` | Open a series, a report or a settings page in the app window |

### Steps

| Capability | Step | Example |
|---|---|---|
| `step.convert` | Turn files the app cannot read into PNG or TIFF | CZI, LIF, VSI |
| `step.describe` | Add data to an image before upload; the server has to accept it first | Scale, sample, order number |
| `step.compute` | Analyze images without the MiViA server | Work offline |
| `step.report` | Build a report on this PC from stored results | PDF offline |

### In the user interface

| Capability | Place |
|---|---|
| `ui.window` | A window of the plugin |
| `ui.command` | An entry in the menu of a series, image or folder, for example "Send to LIMS" |

## What stays closed

- The access key and sign-in. A plugin can read the state of the connection, never the key.
- The database file and the order of work. A mistake there could lose images.
- App updates and other plugins.
- Deleting history or files. A user does that in the app.

## Capabilities

A plugin declares its capabilities in its signed package. The app shows the list before installing and refuses every call that is not covered. An app that does not know a declared capability does not install the plugin and says that a newer app is needed. An update that asks for more is confirmed again.

## Shared data

The app owns all data. A plugin never opens the database; it asks for what it needs and gets a copy in the format of the plugin contract.

- The contract has its own model of folders, series, images, results and reports, separate from the database and from the server API. Both can change without breaking plugins.
- Values and names travel in messages. Images and reports travel as files that the app copies into the staging folder of the plugin.
- The app does not store result values today; it reads them from the server for the preview. It will keep them on this PC while a plugin with `results.read` is installed.

### Events are wake-ups

An event says what changed, not the new data. The plugin then reads everything after the last change it confirmed. Nothing is lost when the PC was off, the plugin failed or a target system did not answer. The same change can arrive twice, so an export has to accept repeats.

## State of the work

| Part | State |
|---|---|
| SDK, starting and stopping plugins, example plugin | done, not yet used by the app |
| `folders.read` (id and name) and `images.save` | in the SDK, the app side is missing |
| Signed package, capabilities, installing and removing | planned for 2.1 |
| Read, events, actions, plugin window and menu entries | planned for 2.1 |
| Steps | later, one by one |

## Writing a plugin

Start with the [SDK](../crates/plugin/sdk/README.md) and the [example plugin](../crates/plugin/example). The decisions behind this are in [ADR 0054](adr/0054-plugins-are-signed-processes-over-grpc.md), [ADR 0055](adr/0055-plugin-ui-in-its-own-window.md) and [ADR 0056](adr/0056-plugins-declare-capabilities-and-get-data-from-the-app.md).
