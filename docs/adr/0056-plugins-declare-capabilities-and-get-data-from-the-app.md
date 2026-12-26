# Plugins declare capabilities and get shared data only from the app

The SDK should let a plugin connect wherever it makes sense, so it offers four general ways instead of hooks for single plugins: read app data, react to events, trigger actions and take over a step. The first three expose what the app window already uses (queries, change feed, use cases) through a separate stable contract. A step is a port with a second implementation and is added one at a time; ADR 0057 replaces steps with offers.

A plugin lists the capabilities it needs in its signed manifest, for example `images.save` or `series.read`. The app shows them before installing and checks them on every call. Data that plugins share with the app (folders, series, images, results, reports) has its own small model in the plugin contract. The app is its only owner and hands out copies; a plugin never opens the database.

Events are wake-ups, as in ADR 0004 and ADR 0006: they carry ids, not data. A finished series can start a plugin in the background; the app finds these series in the database, not in the event stream, and repeats each one until the plugin confirms it. Other events reach only a running plugin and are not repeated. A lost signal, a crash or a PC that was off therefore loses nothing.

Analysis results are not stored on the PC today; the preview reads them from the server. A plugin gets them the same way. Local reports without a server will need them stored, which comes with those reports.

## Considered Options

- Read access to the SQLite file: no code at first, but every migration could break plugins and any plugin could lock the database.
- Passing server responses through: ties plugins to the server API, which changes on its own schedule, and does not fit computing without the server.
- A fixed hook per planned plugin: less work now, but every new idea would need a new app release.
- Giving plugins the commands and types of the app window: no second contract, but they change with every screen, and a plugin would break with each app release.
- No capabilities, because all plugins are ours: a mistake or a taken-over plugin could then use everything, and the user would not see what a plugin does.
- Sending the results inside the signal: a missed signal would be a missed export.

## Consequences

- Every call to the app is listed with its capability in one table; a call that is not listed is refused, and a test compares the table with the contract.
- The contract is wide, so it is a public promise: a new internal feature is exposed on purpose, never by default. The access key, the database, the order of work, updates and deleting stay closed.
- Work with images continues when a plugin with a step fails; the app shows the step as waiting, as it does when the server is not reachable.
- Capabilities limit what the app does for a plugin. They are no sandbox: the process still runs with the rights of the Windows user (ADR 0054).
- A capability is added with its calls and is never widened later; more access is a new capability.
- An unknown capability stops the installation with a hint to update the app. An update of a plugin that asks for more is confirmed again.
- Exports are delivered at least once, so a plugin has to accept the same series twice.
