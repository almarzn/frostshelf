# Spike: adding non-Steam games while Steam is offline

**Question:** Can we add non-Steam games and their artwork to the Steam library without
Steam's UI, its web API, or Steam running at all?

**Answer:** Yes. Everything is local files under `userdata\<accountid>\config\`. The only
rule is that **Steam must not be running while `shortcuts.vdf` is written**.

## How it works

| Piece | Location | Notes |
|---|---|---|
| Shortcut list | `userdata\<id>\config\shortcuts.vdf` | Binary KeyValues: `0x00` map, `0x01` string, `0x02` int32, `0x08` end |
| Capsule (600×900) | `config\grid\<appid>p.png` | |
| Wide capsule (920×430) | `config\grid\<appid>.png` | |
| Hero (1920×620) | `config\grid\<appid>_hero.png` | |
| Logo | `config\grid\<appid>_logo.png` | position in `config\grid\<appid>.json` |
| Icon | path in the shortcut's `icon` field | we store it as `<appid>_icon.png` |

`<appid>` is the shortcut's 32-bit id. We pick it ourselves:
`crc32("\"C:\\path\\game.exe\"" + "App Name") | 0x80000000`, written to the `appid` field.
Steam keeps an explicit `appid` as-is, so artwork names stay stable even if the
name or path changes later. Frostshelf never changes an existing appid.

The account id is the `userdata` folder name (`steamid64 − 76561197960265728`). Display
names come from `config\loginusers.vdf`.

## Why Steam must be closed

* Steam reads `shortcuts.vdf` once at login and keeps the list in memory.
* It **writes the file back** when shortcuts change, when playtime updates, and on exit.
  So a file written while Steam runs is silently overwritten.
* The `grid\` artwork files are re-read when the library view refreshes. Artwork can be
  written at any time; only the shortcut list needs Steam closed.

## Flow in Frostshelf

1. Edits stay in memory (dirty flag + a list of deleted appids).
2. **Sync**:
   * Steam closed: write immediately.
   * Steam running: run `steam.exe -shutdown`, poll until the process is gone (30 s
     timeout), wait about 1.5 s more for the final flush, write, then relaunch `steam.exe`.
   * You can also choose "Write anyway". Steam will likely overwrite the file on exit.
3. **Write safety**: make a timestamped `.bak` (keeps the 5 newest), then **re-read the file
   and merge**: keep the higher `LastPlayTime`, keep shortcuts that appeared on disk in the
   meantime unless the user deleted them, then write to a `.tmp` file and rename it over.

## Findings / caveats

* No network, no Steam login, and no Steam Web API are needed. This works fully offline,
  including Steam's own offline mode.
* Newer Steam clients assign *random* appids to shortcuts added from their UI. Our
  CRC-based ids look like the legacy ones (high bit set) and Steam accepts them.
* Animated SteamGridDB assets (webp/apng) are saved as-is. Recent Steam clients show
  animated capsules, but older ones show only the first frame.
* Controller configs, collections (`cloud-storage-namespace-*.json`) and Steam Input
  layouts are **out of scope**. Collections live in cloud storage and can't be safely
  edited offline.
* The other approach, the "online" path, is to call Steam's internal
  `SteamClient.Apps.AddShortcut` through the CEF debugger (that's what some Deck plugins
  do). It needs Steam running with `-cef-enable-debugging` and is brittle across client
  updates, so we chose the file-based path.
