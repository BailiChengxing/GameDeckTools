# GameDeckTools Context

## Purpose

GameDeckTools is a standalone Windows desktop utility that enriches an existing
GameDeck portable data directory. GameDeck itself must not gain an Internet
dependency through this work.

The utility currently provides two independent workflows:

1. Fill missing Flash game covers from 4399 and 7k7k.
2. Search, download, and extract Nucleus handlers from SplitScreen Hub for
   manual import into GameDeck.

## Product boundaries

- GameDeckTools is a separate Tauri application. Do not import GameDeck source
  code or add this utility to the GameDeck build.
- The utility connects the products only through GameDeck's portable data
  format and downloaded files.
- Cover enrichment may modify `data/state/config.json` and `data/covers/`.
- Handler support must not modify GameDeck handler files, `data/coop`, or same
  screen presets. The user imports the downloaded `.js` file manually.
- GameDeck must remain usable offline. Network work belongs only in
  GameDeckTools.
- The application targets Windows. Linux and macOS behavior is not part of the
  current compatibility contract.

## Architecture

- UI: React 19, TypeScript, and Vite.
- Desktop shell: Tauri 2.
- Backend: Rust commands in `src-tauri/src/`.
- Settings persistence: browser `localStorage` for the selected GameDeck data
  root and handler download directory.
- Cover network work and HTML parsing: Rust with `reqwest` and `scraper`.
- Hub search: Rust WebSocket client speaking the public Meteor DDP protocol.
- Hub package extraction: Rust ZIP reader, followed by static JavaScript
  validation.

Key modules:

- `src/App.tsx`: both workflows and UI state.
- `src/App.css`: layout, responsive behavior, and interaction styling.
- `src-tauri/src/gamedeck.rs`: portable data reads, process guard, cover writes.
- `src-tauri/src/cover_sources.rs`: 4399 and 7k7k adapters.
- `src-tauri/src/hub.rs`: Hub search, package download, and handler extraction.
- `src-tauri/src/models.rs`: IPC payload types.
- `src-tauri/src/lib.rs`: Tauri command registration.

## GameDeck data contract

The user selects a directory containing:

```text
data/
├─ layout.json
├─ state/
│  └─ config.json
├─ cache/
│  └─ library-scan.json
└─ covers/
```

Important behavior:

- Flash games come from `library-scan.json` entries whose `category` is
  `flash`.
- Independent games come from entries whose `category` is `indie`.
- Game identity is `lastScan[].id`.
- A user-facing name comes from `config.games[id].name` first, then the scan
  record name.
- A configured cover comes from `config.games[id].cover`.
- Cover images are stored under `data/covers/`. The configured absolute path is
  authoritative; the deterministic SHA-1-based filename is only an
  implementation detail.
- Before replacing `config.json`, the original is copied to
  `state/config.json.gamedecktools.bak`.
- Unknown configuration fields must be preserved. Never reconstruct the whole
  GameDeck configuration from a partial model.
- Writes use a temporary file followed by a rename.

## Cover workflow

1. The user selects the GameDeck `data` directory.
2. The UI loads Flash games and their current cover state.
3. The search query defaults to the displayed game name but remains editable.
4. The backend queries 4399 and 7k7k concurrently.
5. Results are ranked by title similarity while preserving source result order
   for equal relevance. 4399 results precede 7k7k results.
6. 7k7k real results come from `.about_list .about_item`. The top
   `ul.game_list` is promotional content and must not be treated as search
   results unless a filtered fallback is required. The 7k7k adapter keeps only
   its first result to limit unrelated entries and preview/download work.
7. Candidate previews are fetched through Rust with the source-page `Referer`
   so WebView hotlink restrictions do not produce empty cards.
8. The user selects a result or uses the first valid result.
9. The backend downloads the image with a source-page `Referer`, validates the
   file signature and size, stores it, and updates only the target game's
   `cover` field.

4399 search pages are GBK-encoded. Decode them with `encoding_rs::GBK` before
parsing. 7k7k search pages use UTF-8.

The “一键补齐” workflow:

1. Refuses to start while GameDeck is running.
2. Selects Flash games without a usable cover file.
3. Searches each game name and uses the first result.
4. Skips the game if no result exists, download fails, or the image is invalid.
5. Returns total, filled, skipped, and per-game outcomes.

## Handler workflow

1. The user selects the GameDeck data root.
2. The utility reads the “独立游戏” list from the existing scan catalog.
3. Clicking a game only fills the search input. It must not start a request.
4. The user clicks “搜索 Hub” to initiate the search.
5. Rust connects to `wss://hub.splitscreen.me/websocket`.
6. Rust subscribes to the `handlers` DDP subscription with:

```text
[query, "trend", "down", 36, [], []]
```

7. The handler document ID is on the top-level DDP `added` message, not inside
   `fields`. This is compatibility-sensitive.
8. The current `.nc` package URL is built from `currentPackage`,
   `currentVersion`, and the lowercase handler ID.
9. The `.nc` archive is expected to contain exactly one importable
   `handler.js`.
10. The extracted JS must contain `Game.ExecutableName`, `Game.GUID`,
    `Game.GameName`, and `Game.Play`, and must not exceed 2 MB.
11. The extracted file is saved as `<game name>.js` in the selected download
    directory. Name collisions receive a numbered suffix.

GameDeckTools never executes downloaded JavaScript.

## Safety invariants

- Cover writes are blocked while GameDeck is running.
- GameDeck detection checks for `GameDeck.exe` and development Electron
  processes whose command line references GameDeck.
- Handler downloading does not write GameDeck data and is therefore allowed
  while GameDeck is running.
- Cover downloads are limited to 15 MB.
- Handler packages are limited to 30 MB.
- Extracted handler JavaScript is limited to 2 MB.
- Network operations use timeouts and a desktop user agent.
- Errors are shown in the UI and must not delete or replace user data.

## UI invariants

- Long paths must ellipsize inside their own container.
- Page text is not selectable. Text inputs remain selectable and editable.
- Candidate cover previews are rounded squares using `cover` fitting.
- Clicking a cover preview does not open the source page.
- “设为封面” belongs at the bottom of each candidate card and must remain
  visible when the results area scrolls.
- Large result sets scroll inside the result panel rather than forcing card
  compression.
- The independent game list is filterable.
- Clicking an independent game fills the search field; it does not search.

## Maintenance rules

- Treat the GameDeck data layout and `config.json` shape as compatibility
  sensitive.
- Re-run live tests after changing either website adapter or the Hub protocol.
- Keep site-specific selectors isolated in `cover_sources.rs`.
- Do not silently fall back to guessed cover matches.
- Do not add packaging steps to normal verification unless the user asks for a
  distributable.
- Keep generated artifacts and dependencies out of source control.
