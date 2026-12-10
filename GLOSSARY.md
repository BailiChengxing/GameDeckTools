# GameDeckTools

GameDeckTools is a Windows companion utility that enriches a GameDeck portable
data directory through network-backed cover and handler workflows.

## Language

**Data root**:
The GameDeck portable `data` directory containing `state/`, `cache/`, and
`covers/`.
_Avoid_: Game library, installation directory, GameDeck root

**Managed tool session**:
A GameDeckTools process launched by GameDeck with a data-root argument and the
managed-by-GameDeck marker.
_Avoid_: Standalone launch, background service

**Standalone tool session**:
A GameDeckTools process started by the user without GameDeck's managed-session
marker.
_Avoid_: Independent service, managed session

**User cover**:
A cover explicitly selected by the user from either GameDeck or GameDeckTools.
_Avoid_: Automatic cover, illustrated icon

**Filled cover**:
A cover downloaded automatically for a game with no usable cover or program
icon; it never replaces an existing user cover.
_Avoid_: User cover, batch replacement

**Handler download directory**:
The directory where GameDeckTools stores extracted `.js` handler files for
manual import into GameDeck.
_Avoid_: GameDeck handler storage, same-screen preset
