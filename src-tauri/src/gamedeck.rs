use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use reqwest::header::{REFERER, USER_AGENT};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use sysinfo::{ProcessesToUpdate, System};

use crate::models::{
    AutoFillCoverItem, AutoFillCoverResult, DataRootSummary, LibraryGame, SavedCover,
};

const MAX_COVER_BYTES: usize = 15 * 1024 * 1024;

pub fn prepare_root(root: &str) -> Result<PathBuf, String> {
    let root = PathBuf::from(root);
    if !root.is_dir() {
        return Err("所选目录不存在。".into());
    }
    let config = root.join("state").join("config.json");
    if !config.is_file() {
        return Err("没有找到 state/config.json，请选择 GameDeck 的 data 目录。".into());
    }
    Ok(root)
}

fn read_json(path: &Path) -> Result<Value, String> {
    let bytes = fs::read(path).map_err(|error| format!("读取 {} 失败：{error}", path.display()))?;
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    serde_json::from_slice(bytes)
        .map_err(|error| format!("解析 {} 失败：{error}", path.display()))
}

fn config_path(root: &Path) -> PathBuf {
    root.join("state").join("config.json")
}

fn scan_path(root: &Path) -> PathBuf {
    root.join("cache").join("library-scan.json")
}

pub fn game_deck_running() -> bool {
    let mut system = System::new_all();
    system.refresh_processes(ProcessesToUpdate::All, true);
    system.processes().values().any(|process| {
        let name = process.name().to_string_lossy().to_ascii_lowercase();
        if name == "gamedeck.exe" {
            return true;
        }
        let command = process
            .cmd()
            .iter()
            .map(|part| part.to_string_lossy().to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join(" ");
        name.contains("electron")
            && command.contains("gamedeck")
            && (command.contains("main.js") || command.contains("app.asar"))
    })
}

pub fn summarize(root: &str) -> Result<DataRootSummary, String> {
    let root = prepare_root(root)?;
    let scan = read_json(&scan_path(&root))?;
    let config = read_json(&config_path(&root))?;
    let records = scan
        .get("lastScan")
        .and_then(Value::as_array)
        .ok_or("library-scan.json 中没有 lastScan 游戏目录。")?;
    let overrides = config.get("games").and_then(Value::as_object);
    let flash = records.iter().filter(|record| {
        record.get("category").and_then(Value::as_str) == Some("flash")
    });
    let flash_count = flash.count();
    let covered_count = records
        .iter()
        .filter(|record| record.get("category").and_then(Value::as_str) == Some("flash"))
        .filter(|record| {
            let id = record.get("id").and_then(Value::as_str).unwrap_or("");
            overrides
                .and_then(|games| games.get(id))
                .and_then(|game| game.get("cover"))
                .and_then(Value::as_str)
                .is_some()
        })
        .count();
    let layout_version = read_json(&root.join("layout.json"))
        .ok()
        .and_then(|layout| layout.get("version").and_then(Value::as_u64));

    Ok(DataRootSummary {
        root: root.to_string_lossy().into_owned(),
        config_path: config_path(&root).to_string_lossy().into_owned(),
        scan_path: scan_path(&root).to_string_lossy().into_owned(),
        layout_version,
        game_deck_running: game_deck_running(),
        flash_count,
        covered_count,
    })
}

fn library_games(root: &str, category: &str) -> Result<Vec<LibraryGame>, String> {
    let root = prepare_root(root)?;
    let scan = read_json(&scan_path(&root))?;
    let config = read_json(&config_path(&root))?;
    let records = scan
        .get("lastScan")
        .and_then(Value::as_array)
        .ok_or("library-scan.json 中没有 lastScan 游戏目录。")?;
    let overrides = config.get("games").and_then(Value::as_object);
    let mut games = Vec::new();
    for record in records {
        if record.get("category").and_then(Value::as_str) != Some(category) {
            continue;
        }
        let Some(id) = record.get("id").and_then(Value::as_str) else {
            continue;
        };
        let override_name = overrides
            .and_then(|items| items.get(id))
            .and_then(|item| item.get("name"))
            .and_then(Value::as_str)
            .filter(|name| !name.trim().is_empty());
        let name = override_name
            .or_else(|| record.get("name").and_then(Value::as_str))
            .unwrap_or(id)
            .to_string();
        let cover_path = overrides
            .and_then(|items| items.get(id))
            .and_then(|item| item.get("cover"))
            .and_then(Value::as_str)
            .map(str::to_string);
        games.push(LibraryGame {
            id: id.to_string(),
            name,
            path: record
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            has_cover: cover_path
                .as_deref()
                .map(Path::new)
                .map(Path::is_file)
                .unwrap_or(false),
            cover_path,
        });
    }
    games.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
    });
    Ok(games)
}

pub fn flash_games(root: &str) -> Result<Vec<LibraryGame>, String> {
    library_games(root, "flash")
}

pub fn indie_games(root: &str) -> Result<Vec<LibraryGame>, String> {
    library_games(root, "indie")
}

fn cover_hash(game_id: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(game_id.as_bytes());
    hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1A\n") {
        Some("png")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(b"BM") {
        Some("bmp")
    } else {
        None
    }
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("无效路径：{}", path.display()))?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("创建目录 {} 失败：{error}", parent.display()))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temporary = parent.join(format!(
        ".{}.{}.{}.tmp",
        path.file_name().and_then(|name| name.to_str()).unwrap_or("file"),
        std::process::id(),
        stamp
    ));
    fs::write(&temporary, bytes)
        .map_err(|error| format!("写入临时文件 {} 失败：{error}", temporary.display()))?;
    fs::rename(&temporary, path).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        format!("替换 {} 失败：{error}", path.display())
    })
}

pub async fn save_cover(
    root: &str,
    game_id: &str,
    image_url: &str,
    page_url: &str,
    source: &str,
) -> Result<SavedCover, String> {
    let root = prepare_root(root)?;
    if game_deck_running() {
        return Err("GameDeck 正在运行。请关闭 GameDeck 后再写入封面。".into());
    }
    if !flash_games(root.to_string_lossy().as_ref())?
        .iter()
        .any(|game| game.id == game_id)
    {
        return Err("所选游戏不在当前 Flash 游戏目录中。".into());
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|error| format!("创建下载器失败：{error}"))?;
    let response = client
        .get(image_url)
        .header(USER_AGENT, "Mozilla/5.0 GameDeckTools/0.1")
        .header(REFERER, page_url)
        .send()
        .await
        .map_err(|error| format!("下载封面失败：{error}"))?
        .error_for_status()
        .map_err(|error| format!("封面站点返回错误：{error}"))?;
    if response.content_length().unwrap_or(0) > MAX_COVER_BYTES as u64 {
        return Err("封面文件超过 15 MB 限制。".into());
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("读取封面失败：{error}"))?;
    if bytes.len() > MAX_COVER_BYTES {
        return Err("封面文件超过 15 MB 限制。".into());
    }
    let extension = image_extension(&bytes).ok_or("下载内容不是受支持的图片格式。")?;
    let image_path = root
        .join("covers")
        .join(format!("{}.{}", cover_hash(game_id), extension));
    atomic_write(&image_path, &bytes)?;

    let config_file = config_path(&root);
    let mut config = read_json(&config_file)?;
    let config_object = config
        .as_object_mut()
        .ok_or("config.json 根节点不是对象。")?;
    let games = config_object
        .entry("games")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("config.json 中 games 不是对象。")?;
    let game = games
        .entry(game_id)
        .or_insert_with(|| json!({"tags": []}));
    let game_object = game
        .as_object_mut()
        .ok_or("config.json 中目标游戏记录不是对象。")?;
    game_object.insert(
        "cover".into(),
        Value::String(image_path.to_string_lossy().into_owned()),
    );
    let serialized = serde_json::to_vec_pretty(&config)
        .map_err(|error| format!("序列化配置失败：{error}"))?;
    let original = fs::read(&config_file)
        .map_err(|error| format!("备份配置前读取失败：{error}"))?;
    fs::write(
        root.join("state").join("config.json.gamedecktools.bak"),
        original,
    )
    .map_err(|error| format!("创建配置备份失败：{error}"))?;
    atomic_write(&config_file, &serialized)?;

    Ok(SavedCover {
        image_path: image_path.to_string_lossy().into_owned(),
        config_path: config_file.to_string_lossy().into_owned(),
        source: source.to_string(),
        image_url: image_url.to_string(),
    })
}

pub async fn auto_fill_covers(root: &str) -> Result<AutoFillCoverResult, String> {
    let root_path = prepare_root(root)?;
    if game_deck_running() {
        return Err("GameDeck 正在运行。请关闭 GameDeck 后再一键补齐封面。".into());
    }
    let missing = flash_games(root)?
        .into_iter()
        .filter(|game| !game.has_cover)
        .collect::<Vec<_>>();
    let total = missing.len();
    let mut items = Vec::with_capacity(total);
    let mut filled = 0;
    for game in missing {
        let candidates = match crate::cover_sources::search(&game.name).await {
            Ok(candidates) => candidates,
            Err(error) => {
                items.push(AutoFillCoverItem {
                    game_name: game.name,
                    filled: false,
                    reason: error,
                    image_path: None,
                });
                continue;
            }
        };
        let Some(candidate) = candidates.first() else {
            items.push(AutoFillCoverItem {
                game_name: game.name,
                filled: false,
                reason: "没有找到搜索结果。".into(),
                image_path: None,
            });
            continue;
        };
        match save_cover(
            root_path.to_string_lossy().as_ref(),
            &game.id,
            &candidate.image_url,
            &candidate.page_url,
            &candidate.source,
        )
        .await
        {
            Ok(saved) => {
                filled += 1;
                items.push(AutoFillCoverItem {
                    game_name: game.name,
                    filled: true,
                    reason: format!("已使用 {} 的封面。", candidate.source),
                    image_path: Some(saved.image_path),
                });
            }
            Err(error) => {
                items.push(AutoFillCoverItem {
                    game_name: game.name,
                    filled: false,
                    reason: error,
                    image_path: None,
                });
            }
        }
    }
    Ok(AutoFillCoverResult {
        total,
        filled,
        skipped: total.saturating_sub(filled),
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cover_hash_matches_game_deck_shape() {
        assert_eq!(cover_hash("flash/demo.swf").len(), 40);
        assert_eq!(
            &cover_hash("flash/demo.swf")[..20],
            "a1cbffc85662e49166be"
        );
    }

    #[test]
    fn recognizes_common_image_headers() {
        assert_eq!(image_extension(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(image_extension(b"\x89PNG\r\n\x1A\nrest"), Some("png"));
        assert_eq!(image_extension(b"not an image"), None);
    }

    #[test]
    fn reads_flash_games_and_existing_covers() {
        let root = std::env::temp_dir().join(format!(
            "gamedecktools-data-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(root.join("state")).unwrap();
        fs::create_dir_all(root.join("cache")).unwrap();
        fs::create_dir_all(root.join("covers")).unwrap();
        let cover = root.join("covers").join("existing.png");
        fs::write(&cover, b"\x89PNG\r\n\x1A\n").unwrap();
        fs::write(
            root.join("layout.json"),
            serde_json::to_vec(&json!({"version": 2})).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("state").join("config.json"),
            serde_json::to_vec(&json!({
                "games": {
                    "flash/demo.swf": {
                        "name": "本地改名",
                        "cover": cover
                    }
                }
            }))
            .unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("cache").join("library-scan.json"),
            serde_json::to_vec(&json!({
                "lastScan": [
                    {"id":"flash/demo.swf","name":"Demo","category":"flash","path":"D:/Demo.swf"},
                    {"id":"indie/demo.exe","name":"Indie","category":"indie","path":"D:/Demo.exe"}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let summary = summarize(root.to_string_lossy().as_ref()).unwrap();
        assert_eq!(summary.flash_count, 1);
        assert_eq!(summary.covered_count, 1);
        let games = flash_games(root.to_string_lossy().as_ref()).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].name, "本地改名");
        assert!(games[0].has_cover);
        let indie = indie_games(root.to_string_lossy().as_ref()).unwrap();
        assert_eq!(indie.len(), 1);
        assert_eq!(indie[0].name, "Indie");
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    #[ignore = "live network smoke test"]
    async fn live_downloads_and_writes_forest_ice_fire_cover() {
        let root = std::env::temp_dir().join(format!(
            "gamedecktools-live-cover-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(root.join("state")).unwrap();
        fs::create_dir_all(root.join("cache")).unwrap();
        fs::write(
            root.join("layout.json"),
            serde_json::to_vec(&json!({"version": 2})).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("state").join("config.json"),
            serde_json::to_vec(&json!({"games": {}})).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("cache").join("library-scan.json"),
            serde_json::to_vec(&json!({
                "lastScan": [{
                    "id":"flash/森林冰火人.swf",
                    "name":"森林冰火人",
                    "category":"flash",
                    "path":"D:/森林冰火人.swf"
                }]
            }))
            .unwrap(),
        )
        .unwrap();
        let candidates = crate::cover_sources::search("森林冰火人")
            .await
            .expect("forest ice fire cover search");
        let candidate = candidates
            .iter()
            .find(|item| item.source == "4399")
            .expect("4399 cover");
        let saved = save_cover(
            root.to_string_lossy().as_ref(),
            "flash/森林冰火人.swf",
            &candidate.image_url,
            &candidate.page_url,
            "4399",
        )
        .await
        .expect("write forest ice fire cover");
        assert!(Path::new(&saved.image_path).is_file());
        let config = read_json(&root.join("state").join("config.json")).unwrap();
        assert_eq!(
            config["games"]["flash/森林冰火人.swf"]["cover"]
                .as_str()
                .unwrap(),
            saved.image_path
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    #[ignore = "live network smoke test"]
    async fn live_auto_fill_writes_first_valid_cover() {
        let root = std::env::temp_dir().join(format!(
            "gamedecktools-auto-fill-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(root.join("state")).unwrap();
        fs::create_dir_all(root.join("cache")).unwrap();
        fs::write(
            root.join("layout.json"),
            serde_json::to_vec(&json!({"version": 2})).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("state").join("config.json"),
            serde_json::to_vec(&json!({"games": {}})).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("cache").join("library-scan.json"),
            serde_json::to_vec(&json!({
                "lastScan": [{
                    "id":"flash/森林冰火人.swf",
                    "name":"森林冰火人",
                    "category":"flash",
                    "path":"D:/森林冰火人.swf"
                }]
            }))
            .unwrap(),
        )
        .unwrap();
        let result = auto_fill_covers(root.to_string_lossy().as_ref())
            .await
            .expect("live auto fill");
        assert_eq!(result.total, 1);
        assert_eq!(result.filled, 1);
        assert_eq!(result.skipped, 0);
        assert!(result.items[0]
            .image_path
            .as_deref()
            .map(Path::new)
            .map(Path::is_file)
            .unwrap_or(false));
        let _ = fs::remove_dir_all(root);
    }
}
