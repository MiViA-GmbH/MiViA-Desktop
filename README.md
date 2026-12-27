# MiViA Desktop

MiViA Desktop is the Windows client for [MiViA](https://mivia.ai/en/), the AI microstructure analysis software for metallography. It watches the folder your microscope writes to, sends new micrographs to MiViA for analysis (for example grain size, retained austenite or decarburization depth) and saves the PDF report on your PC.

> **Status:** version 2 is in beta. [MiViA Desktop 1](https://github.com/MiViA-GmbH/MiViA-Desktop-Legacy) remains available in the legacy repository.

![Overview](docs/images/overview.png)

## Features

- Watched folders, each with its own models and report settings. Images that arrive together are analyzed as one series with one report.
- Single images can be sent from Explorer via *Send to > Analyze with MiViA*.
- A local history of all series and reports, with search, CSV export and custom reports built from earlier results.
- Runs in the tray, starts with Windows, survives network outages and updates itself.
- English and German.

The app never moves, renames or deletes your images. They are uploaded only to the MiViA server of your account. Usage statistics are sent only if you enable them.

## Installation

1. Download the installer from [Releases](https://github.com/MiViA-GmbH/MiViA-Desktop/releases). It installs for the current user without administrator rights.
2. Create an API key at [app.mivia.ai/api-keys](https://app.mivia.ai/api-keys).
3. Start MiViA Desktop and follow the setup.

Requires Windows 11 (64-bit), a MiViA account with an active license and HTTPS access to `app.mivia.ai` and `updates.mivia.ai`.

![Setup](docs/images/setup.png)

## Deployment

The installer supports a silent per-user install with `/S`. Server, proxy, updates, upload limits, telemetry, autostart and Explorer integration can be set by policy under `Software\Policies\MiViA\Desktop`. Without a proxy policy the app uses the Windows proxy settings, including PAC and WPAD; proxy authentication is not supported.

Updates are signed and verified before installation. [SECURITY.md](SECURITY.md) describes how to verify an installer.

## Building

Toolchains are pinned in `.prototools` and installed with [proto](https://moonrepo.dev/proto).

```sh
proto use
pnpm install
pnpm tauri dev
pnpm check
```

The Rust core lives in `crates/`, the Tauri shell in `src-tauri/` and the React UI in `ui/`. Architecture decisions are in [docs/adr](docs/adr). Plugins are described in [docs/plugins](docs/plugins).

## FAQ

**Do I need to program anything?**
No. For scripts and integrations, use the [Python client](https://github.com/MiViA-GmbH/MiViA-API-py).

**Which analyses can it run?**
The ones included in your MiViA plan, for example grain size, retained austenite, ferrite, decarburization depth and layer thickness. You choose the models for each watched folder.

**Where are images processed?**
By default on MiViA's servers in Germany, under the GDPR. If your company runs its own MiViA server, images go only there.

## Support

Use *Settings > Support > Report a problem* in the app, or write to support@mivia.ai. Security issues: see [SECURITY.md](SECURITY.md).

## Links

[MiViA website](https://mivia.ai/en/) · [Product and analyses](https://mivia.ai/en/microstructure-analysis-software/) · [Pricing](https://mivia.ai/en/pricing/) · [Python client and CLI](https://github.com/MiViA-GmbH/MiViA-API-py) · [Web app](https://app.mivia.ai)

## License

Copyright © MiViA GmbH. All rights reserved. See [LICENSE](LICENSE).
