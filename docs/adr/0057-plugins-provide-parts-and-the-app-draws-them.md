# Plugins provide parts and the app draws them

A plugin says what it offers and the app draws it. The signed manifest lists the offers in `provides`, each with a point such as `source.provide`, an id, a title and the fields a user fills in. The app shows the offer where the user already looks for it, for example an image source on the page for adding a folder, and passes the choice back to the plugin. No plugin content enters the main window.

All offers are part of the first contract, also those the app does not use yet: image source, file format, computing, report and export. Each one has a plugin in sight. A plugin whose point the app does not support is not installed and the user is told that a newer app is needed. This way a plugin built later needs a newer app, but not a new contract.

A computing plugin takes the place of the MiViA server for the whole app. It owns the connection, sign-in, license and the queue on its device. The app keeps the order of images, the durable queue and the history. It names each job, so a job sent twice after a crash is computed once, and it ends a job only after the result is stored.

A result is an ordered list of parts with all kinds the app can show. It holds no links: pictures are files in the outbox, listed with size and SHA-256, and the host refuses a result with a missing or changed file.

A plugin keeps its settings through the app. Values and secrets are separate calls, secrets are left out of debug output, and a plugin reaches only its own. They live in one file per plugin, written as a whole, with the secrets encrypted by Windows for the current user (DPAPI). A program that runs as the same user can decrypt them, as it can read the access key today.

An image source is bound to a watched folder that the user picks. Everything after the image is saved stays as it is: series, upload, reports and pausing.

The SDK version is a whole number that grows with every change of the contract. A plugin names the lowest one it needs. The app knows its own and the oldest one it still supports, and refuses a plugin outside of them before installing and before each start, in addition to the capability check.

A failed call says what kind of problem it is, and each kind has one reaction of the app: try again, stop and ask the user, give up one image, or show the text. Texts carry English and German, so a stored result can be shown in either language later.

A plugin can also save results of its own for an image or a series. This is for tools that measure on images and masks, partly by hand in their own window. The app shows these results; the reports of the server do not know them.

## Considered Options

- Asking a plugin for extra values after each result: fits a formula, but not a measurement the user makes by hand or one over a whole series.
- One folder for files in both directions: it had to be emptied at every start, and an image that was not handed over yet was lost with it.
- Semantic versions with ranges: the author of a plugin would have to guess the upper limit, while only the app knows what it no longer supports. The contract changes rarely and all plugins are ours, so ranges add rules without a gain.
- The SDK version a plugin was built with: nothing to write, but a rebuilt plugin would stop working in older apps without a reason.
- Hooks added with the first plugin that needs them: less to define now, but each one could change the shape of the contract and break older plugins.
- Plugin pages inside the main window: more freedom for a plugin, but they would share a window with all app commands (ADR 0055) and look different from the app.
- Windows Credential Manager for the secrets, as for the access key: a password and its address could not be saved together, and one secret is limited to 2.5 KB.
- A folder the app makes for a source: one step less, but laboratory images would end up in a place nobody chose, often not on the network drive they belong to.
- Computing chosen per folder: one app would then work with two accounts, licenses and histories at once.
- Result pictures inside the message: simple, but the message limit is 64 MB.
- Settings in a file of the plugin: every plugin would have to protect passwords by itself and the app could not show a form.

## Consequences

- Offers without a real plugin are tried only with the example plugins. An offer is binding from the first released app that supports it.
- Two plugins never talk to each other. A microscope and local computing meet in the app, and either can be replaced alone.
- `promised.txt` lists every call and field of the contract; a test fails when one is changed or removed.
- Fields for a single use, such as images per series, are options of the offer. Passwords are allowed in the settings of the plugin and in the options of an image source.
