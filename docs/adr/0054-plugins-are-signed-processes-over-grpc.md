# Plugins are signed separate processes that talk gRPC over named pipes

From 2.1 a plugin is its own exe, started by the app on first use. App and plugin talk gRPC over two per-user named pipes, one for calls to the plugin and one for calls back to the app. The contract is a set of `.proto` files in the package `mivia.plugin.v1`; the public SDK in this repository holds them together with the Rust code a plugin needs. Plugins are written by MiViA only, live outside this repository and are closed source. This is the model of HashiCorp go-plugin, built with `tonic`.

The app process holds the access key, the only database writer and unfinished work, so plugin and vendor code must not run inside it. A prototype measured 66 ms from process start to the first answer and 0.14 ms for a small call; when the plugin was killed, the app got an error within about 1 ms and kept running.

## Considered Options

- Dynamic library (`abi_stable`, `stabby` or a C interface): Rust has no stable ABI, and one crash in a plugin or vendor DLL ends the app.
- WebAssembly components: good isolation, but no vendor DLLs and no GPU, which the first plugins may need.
- MCP over stdio: made for tool calls by a model; our typed calls would all be extensions of it.
- go-plugin wire compatibility: it knows only Unix sockets and TCP, and a TCP port on the PC is open to every local user.

## Consequences

- The app creates both pipes and the plugin only opens them, so access rights are set in one place and the SDK needs no unsafe code. The pipes follow ADR 0021: random names, a single instance, access for the current user and SYSTEM, no remote clients. The app accepts only the process it started.
- The app starts the plugin, puts it into a job object that ends with the app, and only then sends the pipe names on stdin. The plugin starts no work before that, so nothing it starts can outlive the app.
- The plugin ends when its pipe closes, so stopping it needs no extra call. After 5 seconds the app ends it.
- Images and reports are passed as files in two folders the app names, never inside messages. The plugin never learns the path of a watched folder; it asks the app to save a file there.
- Within `v1` fields and calls are only added. Removing something raises the oldest SDK version the app supports (ADR 0057).
- A plugin package carries a minisign signature made with a key of its own, and its exe the Authenticode signature of ADR 0052. The minisign signature and the hash of every file are checked before every start, because the user can write to the install folder; the Authenticode signature is checked when installing. Without internet Windows cannot check whether the certificate was revoked; the plugin is then installed on the minisign signature alone, because PCs without internet are a reason to have plugins. As in ADR 0050, a program that already runs as the user can still add a DLL after the check or change the plugin in memory; this is accepted.
- A plugin runs with the rights of the Windows user. The separate process protects the app from crashes; only the signature protects the user from a hostile plugin. Plugins by other authors would need a new decision.
- The SDK is licensed under Apache-2.0, unlike the rest of the repository.
