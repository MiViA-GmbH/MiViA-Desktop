# Plugins

A plugin adds a function to MiViA Desktop without changing the app. It is a separate, signed Windows program by MiViA that the app starts, calls and stops. Plugins are planned for release 2.1.

![Plugin architecture for MiViA Desktop](images/plugins.png)

The SDK is meant to be flexible: a plugin can connect in every place where it makes sense, and it can read what the app knows. The places below follow from four general ways to connect, not from single plugins.

## Four ways to connect

| Way | What it gives a plugin | Inside the app |
|---|---|---|
| **Read** | Data of the app, asked for at any time | The queries the app window uses |
| **Events** | A wake-up when something changes, also with the plugin window closed | The change feed (ADR 0006) |
| **Actions** | Doing what a user can do | The use cases behind the buttons |
| **Offers** | Adding a part the user can choose, drawn by the app | A place in the app that lists what plugins offer |

The first three reuse what the app already has, so they are broad from the start. For an offer the plugin says what it can do and the app shows it in its own style.

### Read

| Capability | Data |
|---|---|
| `app.read` | App version, language, connection state and why work waits (offline, license, access key) |
| `account.read` | Account name, server address, license state and remaining images |
| `folders.read` | Watched folders: name, paused or missing, model set, open series |
| `models.read` | Models and customizations the account can use |
| `series.read` | Series and their images with states, report states, history |
| `results.read` | Values, tables and charts, result pictures and masks on request |
| `images.read` | Original images |
| `reports.read` | Saved report files |

### Events

Series finished, series changed, folder changed, attention needed, connection changed, models changed, settings changed.

An event needs the capability that covers its data, for example a finished series needs `series.read`. Only a finished series can start a plugin in the background. The other events reach it while it runs and are not repeated. A folder or series event without an id means that many things changed at once and the plugin should read everything again.

### Actions

| Capability | Actions |
|---|---|
| `images.save` | Save an image to a watched folder |
| `series.control` | Finish a series |
| `reports.create` | Create a report from chosen series |
| `results.save` | Add its own result to an image or a series, also after measuring by hand; shown in the app, not in the reports of the server |
| `folders.control` | Pause and resume a watched folder |
| `app.notify` | Show a Windows notification |
| `app.open` | Open a series, a report or a settings page in the app window |

### Offers

A plugin lists its offers in `provides` of `plugin.json`: point, id, title and the options a user sets. One plugin can offer several parts.

| Capability | Offer | Where the user meets it | Example |
|---|---|---|---|
| `source.provide` | Images from a device, saved to a folder the user picks. Address and password belong to the source, so one plugin runs several devices | Adding a folder | Microscope |
| `format.provide` | Turning files the app cannot read into PNG or TIFF; a damaged scene does not stop the others | Works by itself, by file extension | CZI, LIF, VSI |
| `compute.provide` | Computing in place of the MiViA server | Setup and account | Work offline |
| `report.provide` | A report file from chosen series | Creating a report | PDF offline |
| `export.provide` | Passing on a finished series; the app shows whether it was sent, waits or was rejected, and can send it again | Folder settings | LIMS |

Two plugins never talk to each other. A microscope plugin fills a folder and a computing plugin gets the images from the app, so either can be replaced alone.

### Settings and status

`settings.own` lets a plugin keep its settings and secrets in the app. It declares the fields, the app draws the form and the plugin checks the values. It can also save values that are not in the form, such as a token. Everything is in one file per plugin and Windows encrypts the secrets for the current user; removing the plugin deletes the file. `status.show` tells the user how the plugin or one of its sources is doing.

### User interface

`ui.window` gives a plugin its own window, `ui.command` an entry in the menu of a series, image or folder. A menu entry can open the window with the chosen image. The page can read large files of its plugin and use the graphics card, so tools for measuring on images fit in a plugin.

## Capabilities

A plugin declares its capabilities in its signed package. The app shows the list before installing and refuses every call that is not covered. An app that does not support a declared capability does not install the plugin and says that a newer app is needed. An update that asks for more is confirmed again.

## Versions

The SDK has a version number. A plugin names the lowest one it needs, and an app knows its own and the oldest one it supports. The app compares them before installing and before each start. A plugin built for a newer SDK asks for a newer app. A plugin that is too old after an app update stays in the list with a note and does not start.

## Shared data

The app owns all data. A plugin never opens the database; it asks for what it needs and gets a copy in the format of the plugin contract.

- The contract has its own model of folders, series, images, results and reports, separate from the database and from the server API. Both can change without breaking plugins.
- Values and names travel in messages. Images and reports travel as files: the inbox of the plugin holds what the app gives it, the outbox what it gives the app.
- Result values come from the server each time a plugin asks, so `results.read` needs a connection. Storing them on this PC is planned for reports without a server.
- A result is an ordered list of values, tables, pictures, charts, raw measurements and remarks. A computing plugin returns it complete: data in the message, pictures as files with size and SHA-256, no links.

### Events are wake-ups

An event says what changed, not the new data; the plugin reads what it needs. The app repeats a finished series until the plugin confirms it, so nothing is lost when the PC was off, the plugin failed or a target system did not answer. The same series can arrive twice, so an export has to accept repeats. Series that were closed before the plugin was installed are not sent.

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

## Writing a plugin

Start with the [SDK](../crates/plugin/sdk/README.md) and the [example plugin](../crates/plugin/example). The decisions behind this are in [ADR 0054](adr/0054-plugins-are-signed-processes-over-grpc.md), [ADR 0055](adr/0055-plugin-ui-in-its-own-window.md), [ADR 0056](adr/0056-plugins-declare-capabilities-and-get-data-from-the-app.md) and [ADR 0057](adr/0057-plugins-provide-parts-and-the-app-draws-them.md).
