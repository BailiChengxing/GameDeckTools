# GameDeck-managed sessions follow GameDeck's lifecycle

**Status**: accepted

GameDeckTools remains an independent Tauri application but may be distributed
by GameDeck as a prebuilt external executable. GameDeck launches it from
Settings with `--data-root <absolute data path>` and
`--managed-by-gamedeck`. Managed mode locks the data root, enables live cover
file updates, and is tracked as a child process.

GameDeck starts a cover-directory watcher before the managed session and closes
it when the tool exits, crashes, or GameDeck exits; GameDeck also terminates the
managed child on shutdown. A managed session writes only deterministic cover
files in `data/covers/`, never `state/config.json`. Standalone sessions keep the
existing config-writing workflow but remain blocked while GameDeck is running.

The default handler directory is `download` beside the running
`gamedecktools.exe`. It is created at startup. Existing explicit custom
directories are preserved, while the former default directory is migrated.
GameDeck uses this directory as the import dialog's default path only when the
tool executable and directory both exist. If the executable directory is not
writable, handler search remains available, downloading is disabled until the
user chooses another directory, and GameDeck falls back to its normal picker.

GameDeck refuses a managed launch while any GameDeckTools process is already
running. This avoids concurrent managed and standalone cover writers.
