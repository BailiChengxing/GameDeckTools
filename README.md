# GameDeck Tools

GameDeck Tools is an independent Tauri desktop utility for enriching a portable
GameDeck data directory. It does not import GameDeck source code or add network
features to GameDeck.

## Documentation

- [Durable product and architecture context](docs/CONTEXT.md)
- [Current verification status and known gaps](docs/STATUS.md)

## Features

### Flash covers

- Select the GameDeck `data` directory.
- Read Flash games from `cache/library-scan.json`.
- Search 4399 and 7k7k by the displayed game name.
- Preview results, choose one manually, or use the first valid result.
- Use “一键补齐” to process all games missing covers and skip failures.
- Treat cached EXE/LNK icons as existing artwork so those games are not shown as
  missing or processed again.
- Save the image under `data/covers/` and update
  `data/state/config.json`.
- Refuse to write while GameDeck is running.
- Keep a backup at `data/state/config.json.gamedecktools.bak` before each write.

### Nucleus handlers

- Read the GameDeck “独立游戏” library, with a filterable list and one-click
  search by game name.
- Search SplitScreen Hub manually by game name.
- Show verified status, handler version, author, and download count.
- Download the public `.nc` package, extract `handler.js`, and validate its
  Nucleus entry points.
- Save the extracted file to the selected download directory. GameDeck data is
  not modified; import the file manually in GameDeck.

## Development

```powershell
npm install
npm run tauri dev
```

`target/debug/gamedecktools.exe` is a development binary. It expects the Vite
server at `http://localhost:1420` and must not be opened directly.

To run the application without starting the development server, use:

```text
src-tauri/target/release/gamedecktools.exe
```

This release executable embeds the frontend. Build it without an installer with:

```powershell
npm run tauri -- build --no-bundle
```

Local checks:

```powershell
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```

Live network smoke tests:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml live_ -- --ignored --nocapture
```

These cover:

- 4399 search and cover writing for 森林冰火人.
- 7k7k search availability through the combined cover search.
- SplitScreen Hub search, package download, extraction, and validation for
  Terraria.

## Build

```powershell
npm run tauri build
```

The unpacked application is generated under `src-tauri/target/release`.
