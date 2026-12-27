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
- **Install on a TV:** LG webOS (IP and Developer Mode passphrase) or Samsung Tizen (IP and signing profile). On 2018 and 2019 LGs (webOS 4) it makes and installs their lighter package by itself.
- **Build packages:** the Android APK and the portable Windows zip of the native app.
- **Stremio account:** sign in and install the local addons (Torrentio, Subgen, Live TV and others), with the state of each server and addon. If the PC's IP changes, syncing replaces the old address of the same addon instead of leaving a dead copy in the account.
- **Dependencies:** disk size, download and removal of each service's dependencies (npm, Rust builds, Subgen's `.venv`), the TV app, LG's webOS CLI and Samsung's Tizen CLI.
- **Activity:** logs of every operation, searchable, with errors highlighted.

Processes started by the panel are tied to Windows Job Objects, so closing it ends their whole process tree. You need PowerShell 7 and the tools each project uses. Python services still need their own Python environment, and TV installs need the SDKs and a TV on the network.

## Missing projects

Use Clone in the server list or in Settings › Detected projects. Without Git installed the button becomes Download, and the panel fetches and extracts the zip of the default branch instead (no history or submodules, so some projects may need extra setup). Existing folders are never overwritten. Follow the progress in Activity.

## Torrentio on other devices

To use the Torrentio fork on another device on the same network, open `http://PC_IP:7000/sort=qualitysmallest/configure` and install it in the Stremio account that device uses. The panel has to stay open on the PC. Without a database of its own (`DATABASE_URI` in Settings), it uses the public catalog as its source and applies the fork's filters and sorting locally.

Two addons come from the same server on port 7000: **Torrentio Fork** and **Torrentio Fork RD**. To get the RD one, save your Real-Debrid key (real-debrid.com/apitoken) in Settings › Torrentio; it is kept in the Windows Credential Manager. Each one has its own Install and Remove buttons in Stremio account.

## Playing torrents on the TV

A torrent needs a streaming server, which downloads the pieces and hands the video to the player. The TV app lets you choose, in Settings › Where torrents download:

- **TV server:** ships inside the app, on LG and Samsung, and runs on the TV itself. No PC needed, but it is slower and doesn't convert formats the TV can't play. Recent TVs make the scene strip, X-Ray and subtitle timing by themselves; older ones go without.
- **PC server:** the panel's **Streaming** (port 11470). It converts formats, makes the scene strip for older TVs too, except the 2018 and 2019 LGs (X-Ray needs Subgen) and is faster; the PC must stay on.

For the PC server, download **Servidor de streaming** under Dependências: Stremio's official `server.js` (4.24.0, from dl.strem.io) with FFmpeg 9.1, both checked by SHA-256. It runs on the PC's Node; the Stremio desktop is not needed. When stremio-mobile is cloned, the panel applies the phone server's tuning: speed limits give way when the player runs short of video, and a late block the player waits on is asked again from another peer. Subgen uses the same FFmpeg.

The PC's address comes filled in on the TV app when the panel installs it. If the Stremio desktop is open, it already holds port 11470 and serves the TV just the same.
