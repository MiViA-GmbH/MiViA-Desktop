# Plugin reference

Everything a plugin can declare, call and answer. For explanations see the [guide](guide.md); for the exact types the [contract](../../crates/plugin/sdk/proto/mivia/plugin/v1). A test compares this page and [plugin.schema.json](plugin.schema.json) with the code.

**In the app** says whether MiViA Desktop supports it today. A plugin that declares something the app does not support is not installed.

## Capabilities

| Capability | Allows | Calls | In the app |
|---|---|---|---|
| `app.read` | Version, language, why work waits | `GetApp` | yes |
| `account.read` | Account name, server, remaining images | `GetAccount` | yes |
| `folders.read` | Watched folders | `ListFolders` | yes |
| `models.read` | Models and customizations | `ListModels` | yes |
| `series.read` | Series, their images and reports | `ListSeries`, `GetSeries` | yes |
| `results.read` | Results of an image | `GetResults` | yes |
| `images.read` | Original images | `CopyImage` | yes |
| `reports.read` | Saved report files | `CopyReport` | yes |
| `images.save` | Save an image to a watched folder | `SaveImage` | yes |
| `series.control` | Finish a series | `FinishSeries` | yes |
| `reports.create` | Create a report | `CreateReport` | yes |
| `folders.control` | Pause and resume a folder | `PauseFolder`, `ResumeFolder` | yes |
| `app.notify` | Show a notification | `Notify` | yes |
| `app.open` | Open a page, a report or the own window | `Open` | yes |
| `ui.window` | Have a window | `SendToWindow` | yes |
| `ui.command` | Have menu entries | answers `RunCommand` | series only |
| `settings.own` | Keep settings and secrets | `GetSettings`, `GetSecret`, `SaveSettings`, answers `CheckSettings` | yes |
| `status.show` | Show a state | `SetStatus` | yes |
| `source.provide` | Be an image source | `AddSourceImage`, `FinishSourceSeries`, answers `StartSource`, `StopSource`, `CheckSettings` | yes |
| `results.save` | Add own results | `SaveResult`, `RemoveResult` | no |
| `export.provide` | Pass on finished series | answers `ExportSeries` | no |
| `report.provide` | Build report files | answers `BuildReport` | no |
| `compute.provide` | Compute in place of the server | answers `GetComputeState`, `ListComputeModels`, `StartJob`, `GetJobs`, `GetJobResult`, `EndJob` | no |
| `format.provide` | Convert files the app cannot read | answers `ConvertImage` | no |

In Rust every call is a method of `session.app` in snake case, for example `GetSeries` is `app.get_series(GetSeriesRequest { series_id })`.

## Calls to the app

A staged name is the name of a file in the inbox or outbox, without a path. It may hold letters, digits, `.`, `-` and `_`.

| Call | Request | Answer | Notes |
|---|---|---|---|
| `GetApp` | | `version`, `language` (`en`, `de`), `waiting` | `waiting` lists why uploads stand still: `OFFLINE`, `SERVICE_UNAVAILABLE`, `NETWORK_BLOCKED`, `SIGN_IN`, `LICENSE`, `APP_TOO_OLD` |
| `GetAccount` | | `account`: `name`, `server_url`, `remaining_images` | No account when nobody is signed in |
| `ListFolders` | | `folders`: `id`, `name`, `paused`, `missing`, `open_series_id` | The path is never given |
| `ListModels` | | `models`: `id`, `name`, `customizations` | `Offline` when the models could not be loaded |
| `ListSeries` | `folder_id`, `finished_only`, `page_token` | `series`, `next_page_token` | Newest first. Send `next_page_token` back until it is empty |
| `GetSeries` | `series_id` | `series`, `images`, `reports` | A series has `id`, `name`, `folder_id`, `open`, `opened_at`, `closed_at` (UTC, ISO 8601), `images`, `images_failed`, `images_active`. Images and reports have `id`, `file_name` and a `state`: `ACTIVE`, `DONE`, `FAILED` |
| `GetResults` | `image_id`, `with_pictures` | `results` | One per model. Without `with_pictures` the pictures are listed with an empty `staged_name`. Needs a connection; `NotFound` when the result is gone |
| `CopyImage` | `image_id` | `image`: `staged_name`, `file_name` | Copy of the original in the inbox |
| `CopyReport` | `report_id` | `staged_name` | Copy in the inbox. Fails when the user moved or changed the file |
| `SaveImage` | `folder_id`, `staged_name`, `file_name` | `file_name` | Takes the file from the outbox. An existing name gets a number, the answer has the final name |
| `FinishSeries` | `series_id` | | |
| `CreateReport` | `series_ids`, `name`, `formats` (`PDF`, `CSV`) | | Made by the server, saved in the report folder |
| `PauseFolder` | `folder_id` | | |
| `ResumeFolder` | `folder_id` | | |
| `Notify` | `title`, `text`, `target` | `shown` | Texts are cut at 300 characters. A click opens the target. `shown` is false when notifications are off |
| `Open` | `target` | | Folder, series, image, report, or `own`: `WINDOW`, `SETTINGS` |
| `SendToWindow` | `name`, `payload_json` | | Does nothing when the window is closed |
| `GetSettings` | | `settings` | Values only, never secrets |
| `GetSecret` | `name` | `secret` | Empty when it is not set |
| `SaveSettings` | `settings`, `secrets`, `removed` | | All or nothing. At most 1 MB per plugin, names up to 100 characters |
| `SetStatus` | `source_id`, `text`, `problem` | | Empty `source_id` means the plugin itself. A problem is also shown on the overview |
| `AddSourceImage` | `source_id`, `staged_name`, `file_name`, `data` | `file_name` | Like `SaveImage`, for the folder of the source. `data` is not used yet |
| `FinishSourceSeries` | `source_id` | | Looks for new images in the folder and closes its series. `NotFound` while the folder is paused or missing |
| `SaveResult` | `target`, `name`, `title`, `parts`, `verdict` | | Image or series. The same `name` replaces the earlier result |
| `RemoveResult` | `target`, `name` | | |

Errors arrive as `AppError`:

| Error | Meaning | What to do |
|---|---|---|
| `Gone` | The app closed the connection | End |
| `NotAllowed` | The capability is not declared | Fix `plugin.json` |
| `Offline` | Not reachable or not ready | Try later |
| `NotFound` | The id or the result does not exist | Skip it |
| `Refused` | The app said no, the text says why | Show or log it |

## Calls to the plugin

| Call | Method in Rust | Request | Answer | Time |
|---|---|---|---|---|
| `Call` | `call` | `method`, `payload_json` | `payload_json` | no limit |
| `HandleEvent` | `event` | `kind`, `target` | | 10 seconds; 10 minutes for `SERIES_FINISHED` and `OWN_SETTINGS_CHANGED` |
| `RunCommand` | `command` | `command`, `target` | `text` | no limit |
| `CheckSettings` | `check_settings` | `provider`, `settings`, `secrets` | `problems` (`field`, `text`), `text` | 1 minute |
| `StartSource` | `start_source` | `provider`, `source_id`, `name`, `options`, `secrets` | | 1 minute |
| `StopSource` | `stop_source` | `provider`, `source_id` | | 10 seconds |
| `ConvertImage` | `convert_image` | `provider`, `file` | `images`: `image`, `data` or `problem` each | open |
| `GetComputeState` | `get_compute_state` | `provider` | `version`, `remaining_images`, `problem` | open |
| `ListComputeModels` | `list_compute_models` | `provider` | `models`: `id`, `name`, `description`, `version`, `customizations` | open |
| `StartJob` | `start_job` | `provider`, `job_id`, `image`, `model`, `data` | | open |
| `GetJobs` | `get_jobs` | `provider`, `job_ids` | `jobs`: `job_id`, `state`, `percent`, `problem` | open |
| `GetJobResult` | `get_job_result` | `provider`, `job_id` | `result`, `files` | open |
| `EndJob` | `end_job` | `provider`, `job_id` | | open |
| `BuildReport` | `build_report` | `provider`, `series_ids`, `name`, `options`, `language`, `decimal_comma`, `include_images` | `files`: `staged_name`, `file_name` | open |
| `ExportSeries` | `export_series` | `provider`, `series_id`, `options`, `resend` | `outcome` (`SENT`, `REJECTED`), `text`, `url` | open |

`provider` is the `id` of the offer in `plugin.json`. "Open" means that the app does not make this call yet, so the limit is not decided. `state` of a job: `UNKNOWN`, `WAITING`, `RUNNING`, `DONE`, `FAILED`.

A plugin answers an error with `CallError`: `UnknownMethod`, `InvalidPayload`, or `Failed` with a problem of one of these kinds: `CONNECTION`, `SIGN_IN`, `LICENSE`, `SETTINGS`, `IMAGE`, `MODEL`, `RESOURCES`, `OTHER`.

## Events

| Event | Needs | Target | Starts the plugin |
|---|---|---|---|
| `SERIES_FINISHED` | `series.read` | series | yes, with `"background": ["series.finished"]`; repeated until confirmed |
| `SERIES_CHANGED` | `series.read` | series, or none | no |
| `ATTENTION_NEEDED` | `series.read` | none | no |
| `FOLDER_CHANGED` | `folders.read` | folder, or none | no |
| `MODELS_CHANGED` | `models.read` | none | no |
| `CONNECTION_CHANGED` | `app.read` | none | no |
| `SETTINGS_CHANGED` | `app.read` | none | no |
| `OWN_SETTINGS_CHANGED` | `settings.own` | none | yes |

A series or folder event without a target means that many things changed at once: read everything again.

## Results

An `ImageResult` has `model`, `model_version` and an ordered list of `parts`. Parts with the same `row` are shown next to each other. Labels are a `Text` with `en` and `de`.

| Part | Holds |
|---|---|
| `values` | `key`, `label`, `unit`, `number` or `text`, `hint`, `group`, `color`, `verdict` (`PASSED`, `FAILED`) |
| `table` | `label`, `columns` (`label`, `unit`), `rows` of `cells` with `number` or `text`, and a `color` |
| `picture` | `label`, `staged_name`, `legend` (`label`, `color`) |
| `histogram` | `label`, axes `x` and `y` (`label`, `unit`), `bins`: `x` as `number`, `text` or `range` (`from`, `to`), `y`, `color` |
| `bar_chart` | `x`, `sets` (`key`, `label`), `groups` (`label`, `color`, one of `values` per set) |
| `xy_chart` | `label`, `x`, `y`, `lines` (`label`, `joined`, `points`, `color`, `x`, `y`, `point_sizes`) |
| `measurements` | Raw values: `label`, `columns` (`label`, `values`) |
| `remark` | `label`, `title`, `text`, `level` (`INFO`, `WARNING`, `ERROR`) |

`files` in the answer to `GetJobResult` lists every picture with `staged_name`, `size` and `sha256`. The helper `staged_file` fills them in. `ImageData` has `micrometers_per_pixel` and `values`.

## plugin.json

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | text | yes | Lowercase letters, digits and `-`, starts with a letter, at most 40. Never change it: it names the data folder |
| `name` | text | yes | Shown to the user |
| `version` | text | yes | Semantic version of the plugin |
| `sdk` | number | yes | Lowest SDK version it needs |
| `exe` | text | yes | Program in the top folder, listed in `files` |
| `window` | text | no | Start page, listed in `files`; needs `ui.window` |
| `capabilities` | list | yes | See above |
| `background` | list | no | Only `series.finished` |
| `commands` | list | no | `id`, `target` (`folder`, `series`, `image`, `report`), `title`; needs `ui.command` |
| `settings` | list of fields | no | Needs `settings.own` |
| `provides` | list of offers | no | `point`, `id`, `title`, `icon`, `options`, `extensions` |
| `files` | object | yes | Every file with an empty text; packing fills in the SHA-256 |

A `title` or `hint` is an object with `en` (required) and `de`. `point` is a capability that ends in `.provide`. `extensions` is required for `format.provide` and not allowed elsewhere: lowercase, without a dot. An unknown field means "needs a newer app".

A field has `name`, `kind`, `title`, `hint`, `required`, `default` and `choices`:

| `kind` | Value | Notes |
|---|---|---|
| `text` | text | |
| `number` | number | |
| `password` | text | Kept encrypted. Allowed in `settings` and in the `options` of an image source. No `default` |
| `choice` | `value` of one of `choices` | `choices` have `value` and `title` |
| `switch` | true or false | |
| `folder` | path | Picked by the user. No `default` |

## Limits and places

| What | Value |
|---|---|
| One message | 64 MB |
| `plugin.json` | 1 MB |
| All files of a package | 1 GB |
| Starting a plugin | 15 seconds until it has connected |
| Stopping a plugin | 5 seconds, then it is ended |
| Log line on stderr | cut at 2000 bytes |
| Installed plugin | `%LOCALAPPDATA%\ai.mivia.desktop\plugins\<id>`; never write here |
| Data of a plugin | `%LOCALAPPDATA%\ai.mivia.desktop\plugin-data\<id>`: `files` (`data_dir`), `inbox`, `outbox` |
| Page of the window | `/own/files/`, `/own/inbox/`, `/own/outbox/` for own files |
