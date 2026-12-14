**English** | [Português (Brasil)](README.pt-BR.md)

# Stremio Control Center

A Windows desktop panel, in Rust with egui, for running the fork's services and installing it on TVs from one place. The PowerShell worker is built into the executable, so you don't need Python to open it.

## Build and open

```powershell
cargo build --release
.\target\release\stremio-painel.exe
```

In Settings, pick the folder where the fork's repositories live (or set `STREMIO_ROOT`).

## What it does

- **Overview:** start, stop and watch the local services, with the status of each port.
- **Install on a TV:** LG webOS (IP and Developer Mode passphrase) or Samsung Tizen (IP and signing profile).
- **Build packages:** the Android APK and the portable Windows zip of the native app.
- **Stremio account:** sign in and install the local addons (Torrentio, Subgen, Live TV and others), with the state of each server and addon. If the PC's IP changes, syncing replaces the old address of the same addon instead of leaving a dead copy in the account.
- **Dependencies:** disk size, download and removal of each service's dependencies (npm, Rust builds, Subgen's `.venv`), the TV app, LG's webOS CLI and Samsung's Tizen CLI.
- **Activity:** logs of every operation, searchable, with errors highlighted.

Processes started by the panel are tied to Windows Job Objects, so closing it ends their whole process tree. You need PowerShell 7 and the tools each project uses. Python services still need their own Python environment, and TV installs need the SDKs and a TV on the network.

## Missing projects

Use Clone in the server list or in Settings › Detected projects. Without Git installed the button becomes Download, and the panel fetches and extracts the zip of the default branch instead (no history or submodules, so some projects may need extra setup). Existing folders are never overwritten. Follow the progress in Activity.

## Torrentio on other devices

To use the Torrentio fork on another device on the same network, open `http://PC_IP:7000/sort=qualitysmallest/configure` and install it in the Stremio account that device uses. The panel has to stay open on the PC. Without a database of its own (`DATABASE_URI` in Settings), it uses the public catalog as its source and applies the fork's filters and sorting locally.
