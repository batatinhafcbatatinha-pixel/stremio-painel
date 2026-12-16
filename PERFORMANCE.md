# Performance

## 2026-12-16

### Change

Added a `[profile.release]` to `Cargo.toml`: `lto = true`, `codegen-units = 1`, `strip = true`.
`panic` stays `unwind` on purpose: the panel runs log readers, account sync and dependency sizing on
background threads, and with `abort` a panic in any of them would close the whole window.
`opt-level` stays at 3 so egui frames do not get slower.

### Results (release build, Windows 11, x86_64-pc-windows-msvc)

| Metric | Before | After |
|---|---|---|
| `stremio-painel.exe` size | 8,104,960 B (7.73 MiB) | 7,176,704 B (6.84 MiB), -11.5% |
| Startup to first window (median of 7) | 59 ms | 58 ms (no measurable change) |
| Idle CPU, window open on Overview (median of 7, 10 s window) | 9.4 ms/s | 9.4 ms/s (no change) |
| Working set after 3 s idle (median of 7) | 80.8 MiB | 80.4 MiB (no measurable change) |
| Clean `cargo build --release` time | 2 min 11 s | 3 min 19 s |

### Method

- Both binaries built from the same working tree with `cargo build --release` into a separate
  `CARGO_TARGET_DIR`, then copied aside as `before.exe` / `after.exe`.
- A PowerShell script started each binary, timed `Start-Process` until `MainWindowHandle` was set,
  waited 3 s, then read `TotalProcessorTime` over a 10 s idle window and `WorkingSet64` /
  `PeakWorkingSet64` / `PrivateMemorySize64`, and killed the process. Runs were interleaved A/B,
  7 rounds, median reported. Whichever binary ran second in a round showed ~60 ms slower startup;
  swapping the order removed the gap, so startup is reported from the order-swapped run.
- `cargo test`: 12 passed with the change.

### Looked at, not changed

- **Idle CPU (~1% of one core).** It comes from `ctx.request_repaint_after(500 ms)` at the end of
  `App::update` in `src/main.rs`, which redraws twice a second forever to poll the log/account/dependency
  channels. Calling `ctx.request_repaint()` from the sender threads (and dropping the fixed timer, or
  keeping it only while a job is running so the port check still runs) would bring idle CPU close to 0.
  Not done here because `src/main.rs` had uncommitted work in progress.
- **Port probe on the UI thread.** Each frame `App::update` calls `TcpStream::connect_timeout(.., 12 ms)`
  for every running job whose port is not open yet. On Windows a refused localhost connect takes the full
  timeout, so while services start up each frame blocks for 12 ms per pending service (worse when the
  mouse is moving and frames are frequent). Moving it to a background thread or throttling it would fix
  this. Same reason: lives in `src/main.rs`.
- **Activity page.** Every frame it lowercases and clones all log lines (capped at 1000) to apply the
  filter. Cheap at this size; only worth changing together with the items above.
- **Log tailing.** Not a cost: worker output is read line by line from the child's pipes
  (`process_logs::lines`) on dedicated threads; no files are re-read, and the in-memory log is capped
  at 1000 lines (trimmed to 800).
- **Dependency checks.** The Deps page calls `deps::installed` (one `stat` per dependency)
  each frame; folder sizes are computed on a background thread. Negligible.
- **Dependencies.** eframe is already built with only `default_fonts` + `glow`; reqwest already uses
  rustls with default features off. No unused crates found.
