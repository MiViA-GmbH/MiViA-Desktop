# Plugins

A plugin adds a function to MiViA Desktop without changing the app. It is a separate, signed Windows program by MiViA that the app starts, calls and stops. Plugins are planned for release 2.1.

![Where plugins connect to MiViA Desktop](images/plugins.png)

## Where a plugin can connect

| Place | What the plugin does | Example | State |
|---|---|---|---|
| Image source | Takes or fetches images; the app saves them to a watched folder and treats them like any other file | Microscope control | 2.1 |
| Results export | Starts when a series is finished and passes the results on | LIMS, SharePoint | 2.1 |
| Plugin window | Shows its own user interface | Live controls of a device | 2.1 |
| Format converter | Turns files the app cannot read into PNG or TIFF | CZI, LIF, VSI | later |
| Image data | Adds data to an image before upload; the server has to accept it first | Scale, sample, order number | later |
| Local computing | Analyzes images without the MiViA server | Work offline | later |
| Report | Builds a report on this PC from stored results | PDF offline | later |

Sign-in, the database and app updates are closed to plugins. A mistake there could lose work or open the account.

## Capabilities

A plugin declares in its signed package what it needs. The app shows the list before installing and refuses every call that is not covered.

| Capability | Allows |
|---|---|
| `window` | Having a plugin window |
| `folders.read` | Listing watched folders by id and name |
| `images.save` | Saving an image to a watched folder |
| `series.read` | Reading finished series with their images, results and reports |
| `series.finished` | Being started in the background when a series is finished |

Every later place in the table above gets its own capability. An app that does not know a declared capability does not install the plugin and says that a newer app is needed.

## Shared data

The app owns all data. A plugin never opens the database; it asks for what it needs and gets a copy in the format of the plugin contract:

    Folder    id, name
    Series    id, name, folder, state, times
    Image     id, file name, state
    Result    image, model, values with units, result pictures
    Report    id, format, state

- The contract is separate from the database and from the server API, so both can change without breaking plugins.
- Values and names travel in messages. Images and reports travel as files that the app copies into the staging folder of the plugin.
- Results are kept on this PC once a plugin with `series.read` is installed. Today the app reads them from the server only for the preview.

### A series is finished

The signal only wakes the plugin up. The plugin then asks for all finished series after the last one it confirmed, so nothing is lost when the PC was off, the plugin failed or the target system did not answer. A series can arrive twice, for example after a new report, so an export has to accept repeats.

## State of the work

| Part | State |
|---|---|
| SDK, starting and stopping plugins, example plugin | done, not yet used by the app |
| Listing folders and saving an image | in the SDK, the app side is missing |
| Signed package, capabilities, installing and removing | planned for 2.1 |
| Plugin window | planned for 2.1 |
| Stored results, finished series | planned for 2.1 |

## Writing a plugin

Start with the [SDK](../crates/plugin/sdk/README.md) and the [example plugin](../crates/plugin/example). The decisions behind this are in [ADR 0054](adr/0054-plugins-are-signed-processes-over-grpc.md), [ADR 0055](adr/0055-plugin-ui-in-its-own-window.md) and [ADR 0056](adr/0056-plugins-declare-capabilities-and-get-data-from-the-app.md).
