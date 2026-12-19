# Frostshelf

A Rust + egui desktop app for Windows that manages your **non-Steam games**, syncs them
into your Steam library, and adds **SteamGridDB** artwork (capsule, wide capsule, hero,
logo, icon) in the styles you pick. It has a clean, dark, borderless UI on a Windows 11
backdrop: Acrylic by default, with Mica and Tabbed also available.

Shortcuts are written straight to Steam's `shortcuts.vdf`, so it works fully offline.
There is no separate database: the VDF is the source of truth.

## Run

```powershell
cargo run --release
```

The SteamGridDB API key is read from the app settings, then the `SGDB_API_KEY` environment
variable, then `sgdb_key.txt` (next to the exe or in the current folder). `sgdb_key.txt` is
gitignored. You can also paste the key in **Settings**.

## Layout

| File | What |
|---|---|
| `src/model.rs` | shared types (Shortcut, ArtKind, Settings) |
| `src/vdf.rs` | binary + text KeyValues, shortcut appid |
| `src/steam.rs` | Steam path, users, offline load/save with backup + merge, close/relaunch |
| `src/sgdb.rs` | SteamGridDB v2 client |
| `src/artwork.rs` | writes `config\grid` files with Steam's naming |
| `src/app.rs`, `src/theme.rs`, `src/ui_*.rs`, `src/chrome.rs` | egui UI, theme and spacing scale, borderless window chrome |

For how offline syncing works and why Steam has to be closed, see
[SPIKE-offline-add.md](SPIKE-offline-add.md).

## License

MIT. See [LICENSE](LICENSE).
