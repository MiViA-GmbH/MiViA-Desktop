# Plugins declare capabilities and get shared data only from the app

A plugin lists the capabilities it needs in its signed manifest, for example `images.save` or `series.read`. The app shows them before installing and checks them on every call. Data that plugins share with the app (folders, series, images, results, reports) has its own small model in the plugin contract. The app is its only owner and hands out copies; a plugin never opens the database.

"Series finished" is a wake-up, as in ADR 0004: the plugin then reads all finished series after the last one it confirmed, and the app keeps that position per plugin. A lost signal, a crash or a PC that was off therefore loses nothing.

Analysis results are not stored on the PC today; the preview reads them from the server. Exports and later local reports need them, so the app stores the results of finished computations while a plugin with `series.read` is installed.

## Considered Options

- Read access to the SQLite file: no code at first, but every migration could break plugins and any plugin could lock the database.
- Passing server responses through: ties plugins to the server API, which changes on its own schedule, and does not fit computing without the server.
- No capabilities, because all plugins are ours: a mistake or a taken-over plugin could then use everything, and the user would not see what a plugin does.
- Sending the results inside the signal: a missed signal would be a missed export.

## Consequences

- Capabilities limit what the app does for a plugin. They are no sandbox: the process still runs with the rights of the Windows user (ADR 0054).
- A capability is added with its calls and is never widened later; more access is a new capability.
- An unknown capability stops the installation with a hint to update the app. An update of a plugin that asks for more is confirmed again.
- Exports are delivered at least once, so a plugin has to accept the same series twice.
- Stored results are new data about customer images on the PC. They belong to the account, are deleted with the history entry and are part of backups.
