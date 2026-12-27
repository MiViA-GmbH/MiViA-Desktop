# The client's API snapshot tracks production, not dev

The desktop's OpenAPI snapshot is production `/docs/json`, updated by hand with `node scripts/api-snapshot.mjs`. The nightly job "API Compatibility" compares it with the live document of app.mivia.ai through oasdiff and turns red when production no longer fits the app: a path, field or value that is gone, or a new required field in a request. New optional fields are fine, because the client ignores what it does not know.

The areas the desktop does not use are left out by name in `scripts/ci/api-compatibility.sh`, so a new call is checked without anyone adding it to a list. Sign-in, key issuing, language files and client diagnostics are not in the public document and are not checked.

When the job is red, or before a release of the server that breaks the app on purpose, set `minDesktopVersion` on the server. Older versions then say that a newer version is required: without an available update the work goes on, with one the user is asked to restart. The app does not guess from a single unreadable answer that the server has changed, because that would raise false alarms.

## Considered Options

- The server CI pushes its snapshot to the desktop repo: no lag, but cross-system write credentials and no extra safety.
- Track the test server: VPN-only, so GitHub cannot reach it, and it would let releases depend on unreleased behaviour.
