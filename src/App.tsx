import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import "./App.css";

type Tab = "covers" | "handlers";

interface DataRootSummary {
  root: string;
  configPath: string;
  scanPath: string;
  layoutVersion: number | null;
  gameDeckRunning: boolean;
  flashCount: number;
  coveredCount: number;
}

interface LibraryGame {
  id: string;
  name: string;
  path: string;
  kind: string;
  hasCover: boolean;
  hasIcon: boolean;
  coverPath: string | null;
}

interface CoverCandidate {
  source: "4399" | "7k7k";
  title: string;
  pageUrl: string;
  imageUrl: string;
}

interface CoverCandidateView extends CoverCandidate {
  previewUrl: string;
}

interface SavedCover {
  imagePath: string;
  configPath: string;
  source: string;
  imageUrl: string;
}

interface AutoFillCoverItem {
  gameName: string;
  filled: boolean;
  reason: string;
  imagePath: string | null;
}

interface AutoFillCoverResult {
  total: number;
  filled: number;
  skipped: number;
  items: AutoFillCoverItem[];
}

interface HandlerCandidate {
  id: string;
  title: string;
  gameName: string;
  ownerName: string;
  verified: boolean;
  downloadCount: number;
  currentVersion: number;
  packageId: string;
  pageUrl: string;
  coverUrl: string | null;
}

interface DownloadedHandler {
  path: string;
  gameName: string;
  title: string;
  version: number;
  verified: boolean;
  pageUrl: string;
}

interface StartupContext {
  managed: boolean;
  dataRoot: string | null;
}

const DATA_ROOT_KEY = "gamedecktools.dataRoot";
const DOWNLOAD_DIR_KEY = "gamedecktools.downloadDirectory";

function errorText(error: unknown) {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return "操作失败，请稍后重试。";
}

function shortPath(path: string, length = 72) {
  return path.length <= length ? path : `…${path.slice(-(length - 1))}`;
}

function artworkInfo(game: LibraryGame) {
  if (game.hasCover) {
    return { badge: "已设置", detail: "已有封面", tone: "success" };
  }
  if (game.hasIcon) {
    return { badge: "已就绪", detail: "已有程序图标", tone: "success" };
  }
  return { badge: "待补", detail: "缺少封面和图标", tone: "accent" };
}

function searchHandlersHub(query: string): Promise<HandlerCandidate[]> {
  return invoke<HandlerCandidate[]>("search_handlers", { query });
}

function CoverPage({ startupContext }: { startupContext: StartupContext }) {
  const [dataRoot, setDataRoot] = useState(
    () =>
      (startupContext.managed ? startupContext.dataRoot : localStorage.getItem(DATA_ROOT_KEY)) ||
      "",
  );
  const [summary, setSummary] = useState<DataRootSummary | null>(null);
  const [games, setGames] = useState<LibraryGame[]>([]);
  const [selectedId, setSelectedId] = useState("");
  const [filter, setFilter] = useState("");
  const [query, setQuery] = useState("");
  const [candidates, setCandidates] = useState<CoverCandidateView[]>([]);
  const [loadingRoot, setLoadingRoot] = useState(false);
  const [searching, setSearching] = useState(false);
  const [batchRunning, setBatchRunning] = useState(false);
  const [savingKey, setSavingKey] = useState("");
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");

  const loadRoot = async (root: string) => {
    if (!root) return;
    setLoadingRoot(true);
    setError("");
    try {
      const [nextSummary, nextGames] = await Promise.all([
        invoke<DataRootSummary>("inspect_data_root", { root }),
        invoke<LibraryGame[]>("list_flash_games", { root }),
      ]);
      setSummary(nextSummary);
      setGames(nextGames);
      const current =
        nextGames.find((game) => game.id === selectedId) ||
        nextGames.find((game) => !game.hasCover) ||
        nextGames[0];
      if (current) {
        setSelectedId(current.id);
        setQuery(current.name);
      }
      if (!startupContext.managed) localStorage.setItem(DATA_ROOT_KEY, root);
    } catch (loadError) {
      setSummary(null);
      setGames([]);
      setError(errorText(loadError));
    } finally {
      setLoadingRoot(false);
    }
  };

  useEffect(() => {
    if (dataRoot) void loadRoot(dataRoot);
    // The remembered path only needs to load once when the page opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const selectedGame = games.find((game) => game.id === selectedId) || null;
  const filteredGames = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    if (!needle) return games;
    return games.filter(
      (game) =>
        game.name.toLowerCase().includes(needle) ||
        game.id.toLowerCase().includes(needle),
    );
  }, [filter, games]);

  const chooseRoot = async () => {
    if (startupContext.managed) return;
    const chosen = await open({
      directory: true,
      multiple: false,
      title: "选择 GameDeck 的 data 目录",
    });
    if (typeof chosen !== "string") return;
    setDataRoot(chosen);
    setCandidates([]);
    setMessage("");
    await loadRoot(chosen);
  };

  const selectGame = (game: LibraryGame) => {
    setSelectedId(game.id);
    setQuery(game.name);
    setCandidates([]);
    setMessage("");
    setError("");
  };

  const search = async () => {
    if (!query.trim()) return;
    setSearching(true);
    setCandidates([]);
    setMessage("");
    setError("");
    try {
      const results = await invoke<CoverCandidate[]>("search_covers", {
        query: query.trim(),
      });
      const usable: CoverCandidateView[] = [];
      for (let index = 0; index < results.length; index += 6) {
        const batch = await Promise.all(
          results.slice(index, index + 6).map(async (candidate) => {
            try {
              const previewUrl = await invoke<string>("fetch_cover_preview", {
                imageUrl: candidate.imageUrl,
                pageUrl: candidate.pageUrl,
              });
              return { ...candidate, previewUrl };
            } catch {
              return null;
            }
          }),
        );
        usable.push(...batch.filter((item): item is CoverCandidateView => item !== null));
      }
      setCandidates(usable);
      if (!usable.length) {
        setMessage(
          results.length
            ? "搜索结果没有可用封面，请尝试修改搜索词。"
            : "没有找到可用封面，请尝试修改搜索词。",
        );
      }
    } catch (searchError) {
      setError(errorText(searchError));
    } finally {
      setSearching(false);
    }
  };

  const save = async (candidate: CoverCandidateView, key: string) => {
    if (!selectedGame || !summary) return;
    setSavingKey(key);
    setMessage("");
    setError("");
    try {
      const saved = await invoke<SavedCover>("save_cover", {
        root: summary.root,
        gameId: selectedGame.id,
        imageUrl: candidate.imageUrl,
        pageUrl: candidate.pageUrl,
        source: candidate.source,
      });
      setMessage(`封面已保存：${shortPath(saved.imagePath)}`);
      await loadRoot(summary.root);
    } catch (saveError) {
      setError(errorText(saveError));
    } finally {
      setSavingKey("");
    }
  };

  const autoFill = async () => {
    if (!summary) return;
    setBatchRunning(true);
    setMessage("正在搜索并补齐缺失封面，请稍候…");
    setError("");
    try {
      const result = await invoke<AutoFillCoverResult>("auto_fill_covers", {
        root: summary.root,
      });
      await loadRoot(summary.root);
      if (!result.total) {
        setMessage("所有 Flash 游戏都已经有封面或程序图标。");
      } else {
        setMessage(
          `一键补齐完成：成功 ${result.filled} 个，跳过 ${result.skipped} 个，共处理 ${result.total} 个。`,
        );
      }
    } catch (batchError) {
      setError(errorText(batchError));
      setMessage("");
    } finally {
      setBatchRunning(false);
    }
  };

  return (
    <section className="page-grid cover-layout">
      <aside className="panel library-panel">
        <div className="panel-heading">
          <div>
            <span className="eyebrow">FLASH LIBRARY</span>
            <h2>Flash 游戏</h2>
          </div>
          <div className="panel-actions">
            <button
              className="button small primary"
              onClick={() => void autoFill()}
              disabled={
                !summary ||
                (summary.gameDeckRunning && !startupContext.managed) ||
                batchRunning ||
                searching
              }
            >
              {batchRunning ? "补齐中…" : "一键补齐"}
            </button>
            <button
              className="button small"
              onClick={chooseRoot}
              disabled={startupContext.managed}
              title={
                startupContext.managed ? "data 目录由 GameDeck 提供" : "选择 GameDeck data 目录"
              }
            >
              {startupContext.managed ? "由 GameDeck 提供" : "选择 data"}
            </button>
          </div>
        </div>

        {dataRoot ? (
          <div className="path-box" title={dataRoot}>
            <span className={summary?.gameDeckRunning ? "status-dot warning" : "status-dot"} />
            <span className="path-text">{dataRoot}</span>
          </div>
        ) : (
          <button className="empty-state" onClick={chooseRoot} disabled={startupContext.managed}>
            <strong>选择 GameDeck 数据目录</strong>
            <span>选择包含 state 和 cache 的 data 文件夹</span>
          </button>
        )}

        {summary && (
          <div className="metrics">
            <div>
              <strong>{summary.flashCount}</strong>
              <span>Flash 游戏</span>
            </div>
            <div>
              <strong>{summary.coveredCount}</strong>
              <span>已有素材</span>
            </div>
            <div>
              <strong>
                {startupContext.managed && summary.gameDeckRunning
                  ? "受控运行"
                  : summary.gameDeckRunning
                    ? "运行中"
                    : "可写入"}
              </strong>
              <span>GameDeck</span>
            </div>
          </div>
        )}

        <input
          className="search-input compact"
          value={filter}
          onChange={(event) => setFilter(event.target.value)}
          placeholder="筛选本地游戏"
        />
        <div className="game-list">
          {loadingRoot ? (
            <div className="inline-loading">正在读取游戏目录…</div>
          ) : filteredGames.length ? (
            filteredGames.map((game) => {
              const artwork = artworkInfo(game);
              return (
                <button
                  key={game.id}
                  className={`game-row ${game.id === selectedId ? "active" : ""}`}
                  onClick={() => selectGame(game)}
                >
                  <span className="game-letter">{game.name.trim()[0] || "?"}</span>
                  <span className="game-copy">
                    <strong>{game.name}</strong>
                    <small>{artwork.detail}</small>
                  </span>
                  <span className={`badge ${artwork.tone}`}>{artwork.badge}</span>
                </button>
              );
            })
          ) : dataRoot ? (
            <div className="inline-empty">没有匹配的 Flash 游戏</div>
          ) : null}
        </div>
      </aside>

      <main className="panel result-panel">
        <div className="panel-heading">
          <div>
            <span className="eyebrow">COVER FINDER</span>
            <h2>{selectedGame?.name || "选择游戏"}</h2>
          </div>
          {selectedGame && (
            <span className={`badge ${artworkInfo(selectedGame).tone}`}>
              {artworkInfo(selectedGame).detail}
            </span>
          )}
        </div>

        <div className="search-row">
          <input
            className="search-input"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") void search();
            }}
            placeholder="按游戏名称搜索 4399 / 7k7k"
            disabled={!selectedGame}
          />
          <button
            className="button primary"
            onClick={() => void search()}
            disabled={!selectedGame || searching}
          >
            {searching ? "搜索中…" : "搜索封面"}
          </button>
          <button
            className="button"
            onClick={() => candidates[0] && void save(candidates[0], "auto")}
            disabled={
              !candidates.length ||
              !summary ||
              (summary.gameDeckRunning && !startupContext.managed) ||
              !!savingKey
            }
            title="保存第一个有效搜索结果"
          >
            自动第一张
          </button>
        </div>

        {error && <div className="notice error">{error}</div>}
        {message && <div className="notice success">{message}</div>}
        {summary?.gameDeckRunning && !startupContext.managed && (
          <div className="notice warning">
            GameDeck 正在运行。可以搜索和预览，但写入前必须先关闭 GameDeck。
          </div>
        )}

        <div className="candidate-grid">
          {searching ? (
            Array.from({ length: 6 }, (_, index) => (
              <div className="candidate-card skeleton-card" key={index}>
                <div className="candidate-image" />
                <div className="skeleton-line wide" />
                <div className="skeleton-line" />
              </div>
            ))
          ) : candidates.length ? (
            candidates.map((candidate) => {
              const key = `${candidate.source}:${candidate.imageUrl}`;
              return (
                <article className="candidate-card" key={key}>
                    <div className="candidate-image">
                      <img
                        src={candidate.previewUrl}
                        alt={candidate.title}
                        loading="lazy"
                      />
                    </div>
                  <div className="candidate-copy">
                    <div>
                      <span className={`source source-${candidate.source}`}>
                        {candidate.source}
                      </span>
                      <h3 title={candidate.title}>{candidate.title}</h3>
                    </div>
                    <button
                      className="button small primary"
                      disabled={
                        !summary ||
                        (summary.gameDeckRunning && !startupContext.managed) ||
                        !!savingKey
                      }
                      onClick={() => void save(candidate, key)}
                    >
                      {savingKey === key ? "保存中…" : "设为封面"}
                    </button>
                  </div>
                </article>
              );
            })
          ) : (
            <div className="result-empty">
              <div className="empty-mark">◎</div>
              <strong>从左侧选择游戏</strong>
              <span>工具会按游戏名同时查询 4399 和 7k7k，并优先展示名称接近的结果。</span>
            </div>
          )}
        </div>
      </main>
    </section>
  );
}

function HandlerPage({ startupContext }: { startupContext: StartupContext }) {
  const [query, setQuery] = useState("");
  const [dataRoot, setDataRoot] = useState(
    () =>
      (startupContext.managed ? startupContext.dataRoot : localStorage.getItem(DATA_ROOT_KEY)) ||
      "",
  );
  const [indieGames, setIndieGames] = useState<LibraryGame[]>([]);
  const [gameFilter, setGameFilter] = useState("");
  const [loadingGames, setLoadingGames] = useState(false);
  const [downloadDirectory, setDownloadDirectory] = useState(
    () => localStorage.getItem(DOWNLOAD_DIR_KEY) || "",
  );
  const [results, setResults] = useState<HandlerCandidate[]>([]);
  const [searching, setSearching] = useState(false);
  const [downloadingId, setDownloadingId] = useState("");
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");

  useEffect(() => {
    const savedDirectory = localStorage.getItem(DOWNLOAD_DIR_KEY);
    void invoke<string>("default_download_directory", { savedDirectory })
      .then((directory) => {
        setDownloadDirectory(directory);
        localStorage.setItem(DOWNLOAD_DIR_KEY, directory);
      })
      .catch((directoryError) => {
        setDownloadDirectory("");
        setError(errorText(directoryError));
      });
  }, []);

  const loadIndieGames = async (root: string) => {
    if (!root) return;
    setLoadingGames(true);
    setError("");
    try {
      const games = await invoke<LibraryGame[]>("list_indie_games", { root });
      setIndieGames(games);
      if (!startupContext.managed) localStorage.setItem(DATA_ROOT_KEY, root);
    } catch (loadError) {
      setIndieGames([]);
      setError(errorText(loadError));
    } finally {
      setLoadingGames(false);
    }
  };

  useEffect(() => {
    if (dataRoot) void loadIndieGames(dataRoot);
    // Load once using the GameDeck data path remembered by either tool page.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const filteredGames = useMemo(() => {
    const needle = gameFilter.trim().toLowerCase();
    if (!needle) return indieGames;
    return indieGames.filter(
      (game) =>
        game.name.toLowerCase().includes(needle) ||
        game.id.toLowerCase().includes(needle),
    );
  }, [gameFilter, indieGames]);

  const chooseDataRoot = async () => {
    if (startupContext.managed) return;
    const chosen = await open({
      directory: true,
      multiple: false,
      title: "选择 GameDeck 的 data 目录",
    });
    if (typeof chosen !== "string") return;
    setDataRoot(chosen);
    setIndieGames([]);
    await loadIndieGames(chosen);
  };

  const chooseDirectory = async () => {
    const chosen = await open({
      directory: true,
      multiple: false,
      title: "选择 handler 下载目录",
    });
    if (typeof chosen !== "string") return;
    setDownloadDirectory(chosen);
    localStorage.setItem(DOWNLOAD_DIR_KEY, chosen);
  };

  const search = async (requestedQuery = query) => {
    const term = requestedQuery.trim();
    if (!term) return;
    setQuery(term);
    setSearching(true);
    setResults([]);
    setMessage("");
    setError("");
    try {
      const items = await searchHandlersHub(term);
      setResults(items);
      if (!items.length) setMessage("没有找到匹配的 handler。");
    } catch (searchError) {
      setError(errorText(searchError));
    } finally {
      setSearching(false);
    }
  };

  const download = async (candidate: HandlerCandidate) => {
    if (!downloadDirectory) {
      setError("请先选择 handler 下载目录。");
      return;
    }
    setDownloadingId(candidate.id);
    setMessage("");
    setError("");
    try {
      const result = await invoke<DownloadedHandler>("download_handler", {
        candidate,
        downloadDirectory,
      });
      setMessage(
        `${result.gameName} v${result.version} 已下载到 ${shortPath(result.path)}，请在 GameDeck 中手动导入。`,
      );
    } catch (downloadError) {
      setError(errorText(downloadError));
    } finally {
      setDownloadingId("");
    }
  };

  const openDownloadDirectory = async () => {
    if (!downloadDirectory) return;
    setError("");
    try {
      await invoke("open_handler_download_directory", {
        directory: downloadDirectory,
      });
    } catch (openError) {
      setError(errorText(openError));
    }
  };

  return (
    <section className="page-grid handler-layout">
      <aside className="panel library-panel">
        <div className="panel-heading">
          <div>
            <span className="eyebrow">INDIE LIBRARY</span>
            <h2>独立游戏</h2>
          </div>
          <button
            className="button small"
            onClick={chooseDataRoot}
            disabled={startupContext.managed}
            title={
              startupContext.managed ? "data 目录由 GameDeck 提供" : "选择 GameDeck data 目录"
            }
          >
            {startupContext.managed ? "由 GameDeck 提供" : "选择 data"}
          </button>
        </div>

        {dataRoot ? (
          <div className="path-box" title={dataRoot}>
            <span className="status-dot" />
            <span className="path-text">{dataRoot}</span>
          </div>
        ) : (
          <button className="empty-state" onClick={chooseDataRoot} disabled={startupContext.managed}>
            <strong>选择 GameDeck 数据目录</strong>
            <span>读取“独立游戏”分类并一键填入搜索</span>
          </button>
        )}

        <div className="library-count">
          <strong>{indieGames.length}</strong>
          <span>款独立游戏</span>
        </div>
        <input
          className="search-input compact"
          value={gameFilter}
          onChange={(event) => setGameFilter(event.target.value)}
          placeholder="筛选独立游戏"
        />
        <div className="game-list">
          {loadingGames ? (
            <div className="inline-loading">正在读取独立游戏…</div>
          ) : filteredGames.length ? (
            filteredGames.map((game) => (
              <button
                key={game.id}
                className={`game-row ${query === game.name ? "active" : ""}`}
                onClick={() => {
                  setQuery(game.name);
                  setResults([]);
                  setMessage("");
                  setError("");
                }}
                title={`填入 ${game.name}`}
              >
                <span className="game-letter">{game.name.trim()[0] || "?"}</span>
                <span className="game-copy">
                  <strong>{game.name}</strong>
                  <small>点击填入搜索框</small>
                </span>
                <span className="badge accent">填入</span>
              </button>
            ))
          ) : dataRoot ? (
            <div className="inline-empty">没有匹配的独立游戏</div>
          ) : null}
        </div>
      </aside>

      <main className="handler-main">
        <div className="handler-hero">
          <div>
            <span className="eyebrow">NUCLEUS HANDLER HUB</span>
            <h2>手动搜索并下载 handler</h2>
            <p>
              从左侧点击独立游戏可自动填入名称并搜索。下载包会自动提取其中的{" "}
              <code>handler.js</code>，工具不会写入 GameDeck 数据。
            </p>
          </div>
          <div className="download-target panel">
            <span>下载目录</span>
            <strong title={downloadDirectory}>
              {shortPath(downloadDirectory || "尚未选择", 58)}
            </strong>
            <div className="inline-actions">
              <button className="button small" onClick={chooseDirectory}>
                更改目录
              </button>
              <button
                className="button small"
                disabled={!downloadDirectory}
                onClick={() => void openDownloadDirectory()}
              >
                打开目录
              </button>
            </div>
          </div>
        </div>

        <div className="search-row handler-search">
          <input
            className="search-input"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") void search();
            }}
            placeholder="输入游戏名称，例如 Terraria"
          />
          <button
            className="button primary"
            onClick={() => void search()}
            disabled={searching || !query.trim()}
          >
            {searching ? "正在搜索…" : "搜索 Hub"}
          </button>
        </div>

        {error && <div className="notice error">{error}</div>}
        {message && <div className="notice success">{message}</div>}

        <div className="handler-grid">
          {searching ? (
            Array.from({ length: 4 }, (_, index) => (
              <div className="handler-card skeleton-card" key={index}>
                <div className="handler-cover" />
                <div className="skeleton-line wide" />
                <div className="skeleton-line" />
                <div className="skeleton-line" />
              </div>
            ))
          ) : results.length ? (
            results.map((candidate) => (
              <article className="handler-card" key={candidate.id}>
                <div className="handler-cover">
                  {candidate.coverUrl ? (
                    <img src={candidate.coverUrl} alt={candidate.gameName} loading="lazy" />
                  ) : (
                    <span>{candidate.gameName.trim()[0] || "?"}</span>
                  )}
                  <div className="version-ribbon">v{candidate.currentVersion}</div>
                </div>
                <div className="handler-copy">
                  <div className="handler-title-row">
                    <div>
                      <h3>{candidate.gameName}</h3>
                      <p>{candidate.title}</p>
                    </div>
                    <span className={`badge ${candidate.verified ? "success" : "muted"}`}>
                      {candidate.verified ? "已验证" : "未验证"}
                    </span>
                  </div>
                  <dl>
                    <div>
                      <dt>作者</dt>
                      <dd>{candidate.ownerName}</dd>
                    </div>
                    <div>
                      <dt>下载量</dt>
                      <dd>{candidate.downloadCount.toLocaleString()}</dd>
                    </div>
                  </dl>
                  <div className="handler-actions">
                    <a
                      className="button small"
                      href={candidate.pageUrl}
                      target="_blank"
                      rel="noreferrer"
                      onClick={(event) => {
                        event.preventDefault();
                        void openUrl(candidate.pageUrl);
                      }}
                    >
                      查看页面
                    </a>
                    <button
                      className="button small primary"
                      disabled={!!downloadingId || !downloadDirectory}
                      onClick={() => void download(candidate)}
                    >
                      {downloadingId === candidate.id ? "下载并提取中…" : "下载 handler.js"}
                    </button>
                  </div>
                </div>
              </article>
            ))
          ) : (
            <div className="result-empty handler-empty">
              <div className="empty-mark">⌁</div>
              <strong>选择左侧游戏或输入名称开始搜索</strong>
              <span>
                工具会连接 SplitScreen Hub，下载最新的 .nc 包并提取可导入的 handler.js。
              </span>
            </div>
          )}
        </div>
      </main>
    </section>
  );
}

function App() {
  const [tab, setTab] = useState<Tab>("covers");
  const [startupContext, setStartupContext] = useState<StartupContext | null>(null);
  const [startupError, setStartupError] = useState("");

  useEffect(() => {
    void invoke<StartupContext>("startup_context")
      .then(setStartupContext)
      .catch((error) => setStartupError(errorText(error)));
  }, []);

  return (
    <div className="app-shell">
      <header className="app-header">
        <div className="brand">
          <div className="brand-mark">GD</div>
          <div>
            <strong>GameDeck Tools</strong>
            <span>完全独立的数据增强工具</span>
          </div>
        </div>
        <nav className="tabs">
          <button className={tab === "covers" ? "active" : ""} onClick={() => setTab("covers")}>
            封面补充
          </button>
          <button
            className={tab === "handlers" ? "active" : ""}
            onClick={() => setTab("handlers")}
          >
            Handler 下载
          </button>
        </nav>
        <div className="offline-pill">
          <span />
          GameDeck 本体保持离线
        </div>
      </header>
      <div className="content">
        {startupError ? (
          <div className="notice error">{startupError}</div>
        ) : !startupContext ? (
          <div className="inline-loading">正在读取启动参数…</div>
        ) : tab === "covers" ? (
          <CoverPage startupContext={startupContext} />
        ) : (
          <HandlerPage startupContext={startupContext} />
        )}
      </div>
    </div>
  );
}

export default App;
