# 🎮 GSESGv3 — Goldberg Steam Emulator Settings Generator v3

A fast, automated **command-line tool** that generates a complete `steam_settings`
directory for any Steam game, ready to use with the
[Goldberg Steam Emulator (GBE) fork](https://github.com/Detanup01/gbe_fork).

This is a fork of [pranav158/GSE-GenV2](https://github.com/pranav158/GSE-GenV2),
rebuilt on top of v2 with the changes below — renamed to **GSESGv3** to make
clear it's a different project underneath by now.

## ✨ Features

* **App ID or Name** — pass a numeric App ID or search by game name
* **DLC Enumeration** — automatically fetches all DLC IDs and names
* **Achievements & Stats** — downloads the achievement schema in every
  language the store page lists as supported (not just English), icon
  images, and (when the game has any) a `stats.json`
* **Branches & Depots** — retrieves branch info and the full depot ID list
  from Steam's internal appinfo
* **Language Detection** — parses supported languages from Steam store data
* **Interface Extraction** — optionally extracts `steam_interfaces.txt` from `steam_api64.dll`
* **Full config templates** — `configs.app.ini`, `configs.user.ini`,
  `configs.main.ini`, `configs.overlay.ini` are generated from the complete,
  documented GBE defaults (not a stripped-down minimal version), merged with
  your game's actual data
* **Editable defaults** — the full set of default templates, fonts and
  notification sounds is extracted into a `templates/` folder next to the
  exe on first run, so you can tweak your own defaults *before* generating
  instead of patching every output afterwards
* **Bundled emulator DLLs** — automatically downloads the latest
  [gbe_fork](https://github.com/Detanup01/gbe_fork) release, caches it in a
  `release/` folder next to the exe, and copies `steam_api64.dll` /
  `steam_api.dll` straight into the output next to `steam_settings/`
* **Best-effort architecture detection** — skips copying the DLL a game
  doesn't need when Steam's public app data says so clearly enough (falls
  back to copying both when it can't tell)
* **Experimental DLL variant** — optionally use the experimental
  `steam_api64.dll` / `steam_api.dll` from the gbe_fork release instead of
  the regular ones (never touches `steamclient64.dll` / `steamclient.dll`
  either way)
* **Beautiful CLI** — progress bars, spinners, and colored output

## 📥 Download

Grab the latest Windows build from the [Releases](../../releases) page —
it ships as a `.7z` archive containing `gsesg-v3.exe` and three launcher
scripts:

| Script | What it does |
|---|---|
| `generate_settings.bat` | Plain generation, templates/ defaults as-is |
| `generate_settings_userinput.bat` | Also asks for account name, SteamID64, language and IP country — all optional, press Enter to keep the default |
| `generate_settings_experimental.bat` | Same as the plain one, but uses the **experimental** gbe_fork DLLs instead of the regular ones |

## 🔑 Steam Web API Key

You need a free Steam Web API key: https://steamcommunity.com/dev/apikey

- Running via `generate_settings.bat` / `generate_settings_userinput.bat` /
  `generate_settings_experimental.bat`: it asks for the key once and saves it
  to a local `api_key.txt` next to the exe (never shipped, never committed —
  it's in `.gitignore`).
- Running `gsesg-v3.exe` directly: pass `--api-key YOURKEY` or set the
  `STEAM_API_KEY` environment variable.

## 📖 Usage

```shell
# By App ID
gsesg-v3 1245620

# By game name
gsesg-v3 "Elden Ring"

# Custom output directory
gsesg-v3 1245620 --output ./my_settings

# Override username / SteamID64 / language / IP country (otherwise uses templates/configs.user.ini as-is)
gsesg-v3 1245620 --username "gse_user" --steamid "76561197960287930" --language english --ip-country US

# Use the experimental gbe_fork DLLs instead of the regular ones
gsesg-v3 1245620 --experimental

# Unlock all DLC (otherwise uses whatever templates/configs.app.ini already says)
gsesg-v3 1245620 --unlock-all-dlc

# Skip achievement images (faster)
gsesg-v3 1245620 --no-images

# Skip achievements entirely
gsesg-v3 1245620 --no-achievements

# Extract steam_interfaces.txt from a DLL
gsesg-v3 1245620 --steam-api "path/to/steam_api64.dll"

# Combine flags
gsesg-v3 "Elden Ring" --unlock-all-dlc --no-images --username "gse_user"
```

## 📁 Output Structure

```
GameName (AppID)/
├── steam_api64.dll          # copied from the bundled gbe_fork release
├── steam_api.dll            # (only the one(s) the game actually needs, best-effort)
└── steam_settings/
    ├── steam_appid.txt
    ├── supported_languages.txt
    ├── configs.app.ini          # full template + DLC list + unlock_all setting
    ├── configs.user.ini         # full template, username/SteamID/language
    ├── configs.main.ini         # full template, connectivity settings
    ├── configs.overlay.ini      # full template, overlay appearance, font
    ├── emu_version.txt
    ├── branches.json            # branch/build info
    ├── depots.txt               # full depot ID list, from Steam's internal appinfo
    ├── stats.json                # (when the game has any tracked stats)
    ├── achievements.json        # achievement definitions, all supported languages
    ├── steam_interfaces.txt     # (optional) extracted interfaces
    ├── achievement_images/      # achievement icons
    ├── fonts/
    └── sounds/
```

Next to the exe, you'll also find:

```
gsesg-v3.exe
generate_settings.bat
generate_settings_userinput.bat
generate_settings_experimental.bat
api_key.txt         # your own, created on first run — never commit this
templates/          # editable default .ini/font/sound files, seeded on first run
release/            # auto-downloaded gbe_fork release, cached and version-checked
```

## 🛠️ Building from source

```shell
git clone https://github.com/messiahgov/GSESGv3.git
cd GSESGv3
cargo build --release
```

Needs a Rust toolchain (`rustup`) and, on Windows, either the MSVC Build
Tools or MinGW-w64 (GCC + `windres`, used for the embedded version resource).

## 👥 Contributors

- [pranav158](https://github.com/pranav158) ("Mystic") — original author of GSE-GenV2 (v2)
- [messiahgov](https://github.com/messiahgov) — GSESGv3 (v3) changes
- Claude (Anthropic) — AI pair-programming assistant, implementation work on
  the v3 changes above

## 📄 License

MIT, see [LICENSE](LICENSE) — originally authored by
[pranav158](https://github.com/pranav158) ("Mystic") in
[GSE-GenV2](https://github.com/pranav158/GSE-GenV2).

The default `configs.*.ini` templates, notification sounds, and the bundled
[Roboto](https://fonts.google.com/specimen/Roboto) font (Apache License 2.0)
under `assets/` originate from the
[gbe_fork](https://github.com/Detanup01/gbe_fork) / `gse_fork_tools`
ecosystem and are included here only as editable starting defaults.
