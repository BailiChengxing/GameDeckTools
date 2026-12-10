# GameDeckTools Status

Updated: 2026-12-10

Version: **0.1.0**

This file records verified current state. Product and architecture constraints
belong in `docs/CONTEXT.md`.

## Current milestone

The first functional version is implemented:

- Flash covers can be searched, selected, downloaded, and written into a
  GameDeck portable data directory.
- “一键补齐” fills every missing cover with the first valid result and skips
  games with no result or invalid images.
- 4399 and 7k7k adapters are implemented.
- 7k7k parses the real search section instead of the promotional game list.
- 7k7k returns at most one candidate by default.
- Candidate previews are proxied through Rust to avoid hotlink failures.
- SplitScreen Hub handlers can be searched by game name.
- The handler `.nc` package can be downloaded, `handler.js` extracted, and the
  required Nucleus markers validated.
- The UI includes a filterable “独立游戏” list.
- Clicking an independent game only fills the handler search field. The user
  must click “搜索 Hub” to search.
- Long paths ellipsize, page text is not selectable, and cover previews are
  rounded squares.
- Cover result cards use content-sized rows with an independently scrolling
  results area, so the “设为封面” action remains visible.

No GameDeck source files were modified.

## Verified checks

### Frontend

```powershell
npm run build
```

Status: passing. TypeScript compilation and Vite production output succeed.

### Rust unit tests

```powershell
cargo test --manifest-path src-tauri/Cargo.toml
```

Last result:

- 8 local tests passed.
- 5 live network tests ignored by default.
- 0 failures.

### Live network smoke tests

```powershell
cargo test --manifest-path src-tauri/Cargo.toml live_ -- --ignored --nocapture
```

Last result: 5 tests passed.

Verified cases:

- `森林冰火人` produces 4399 cover results.
- A 4399 cover is downloaded and written to a temporary GameDeck data layout.
- 7k7k returns related `无敌流浪汉7` results without the promotional
  `game_list` entries, and its preview is downloadable.
- Auto-fill downloads and writes the first valid cover for a missing game.
- SplitScreen Hub returns the Terraria handler.
- The Terraria `.nc` package downloads successfully.
- `handler.js` is extracted and contains the expected Nucleus markers.

## Distribution status

The user requested no repackaging after the latest UI fixes.

- Source and frontend `dist/` output are current.
- Existing release and NSIS artifacts are stale and are not the source of
  truth.
- Run `npm run tauri build` only when the user explicitly requests a new
  distributable.
- For normal development use:

```powershell
npm run tauri dev
```

Restart `tauri dev` after Rust changes. Frontend-only changes are handled by
Vite hot reload.

## Known limitations

- 4399 and 7k7k are parsed from public search HTML. A site redesign can break
  either adapter.
- Hub search uses an unofficial public Meteor DDP subscription rather than a
  documented versioned REST API.
- GameDeck running detection is process-name/command-line based. It covers the
  packaged application and the normal development Electron command, but it is
  not a filesystem lock.
- Cover writes depend on the current GameDeck `state/config.json` shape.
- GameDeckTools currently covers Windows only.
- There is no automated UI screenshot test for the smallest window size.

## Important implementation notes

- DDP `added` messages identify a handler using the top-level `id` field.
  Looking for `_id` inside `fields` returns no handlers.
- Handler search must call the Rust `search_handlers` command. The frontend
  WebSocket implementation was removed because WebView network behavior was
  unreliable.
- Handler package downloads require `currentPackage` and `currentVersion`.
- Cover writes re-read the current config immediately before replacement.
- `state/config.json.gamedecktools.bak` is updated before each cover write.
- 4399 HTML must be decoded as GBK rather than UTF-8.

## Recommended next work

1. Perform a manual visual acceptance pass at the minimum window size.
2. Add a small UI test for “click independent game → fill only → search button
   triggers request”.
3. Add a UI test for one-click fill progress and skipped-item reporting.
4. Consider aligning generated cover filenames with GameDeck's 20-character
   SHA-1 prefix convention as cleanup, without changing the configured path
   semantics.
5. Add adapter fixture tests from saved 4399 and 7k7k HTML to reduce dependency
   on live-site availability.

## Source map

- UI and workflow state: `src/App.tsx`
- UI styling and responsive rules: `src/App.css`
- Tauri command registration: `src-tauri/src/lib.rs`
- GameDeck data and cover writes: `src-tauri/src/gamedeck.rs`
- Cover source adapters: `src-tauri/src/cover_sources.rs`
- SplitScreen Hub integration: `src-tauri/src/hub.rs`
- IPC models: `src-tauri/src/models.rs`
- Tauri configuration: `src-tauri/tauri.conf.json`
- Developer guide: `README.md`
