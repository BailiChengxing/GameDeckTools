use std::{
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use reqwest::header::USER_AGENT;
use serde_json::{json, Value};
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::models::{DownloadedHandler, HandlerCandidate};

const HUB_WEBSOCKET: &str = "wss://hub.splitscreen.me/websocket";
const MAX_HANDLER_BYTES: usize = 2 * 1024 * 1024;
const MAX_PACKAGE_BYTES: usize = 30 * 1024 * 1024;

fn string_field(fields: &Value, name: &str) -> String {
    fields
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn number_field(fields: &Value, name: &str) -> u64 {
    fields.get(name).and_then(Value::as_u64).unwrap_or(0)
}

fn cover_url(fields: &Value) -> Option<String> {
    fields
        .get("gameCover")
        .and_then(Value::as_str)
        .filter(|cover| !cover.is_empty() && *cover != "no_cover")
        .map(|cover| format!("https://images.igdb.com/igdb/image/upload/t_cover_big/{cover}.jpg"))
}

fn candidate_from_fields(fields: &Value, id: &str) -> Option<HandlerCandidate> {
    let package_id = string_field(fields, "currentPackage");
    if id.is_empty() || package_id.is_empty() {
        return None;
    }
    let game_name = string_field(fields, "gameName");
    if game_name.is_empty() {
        return None;
    }
    Some(HandlerCandidate {
        page_url: format!("https://hub.splitscreen.me/handler/{id}"),
        id: id.to_string(),
        title: string_field(fields, "title"),
        game_name,
        owner_name: string_field(fields, "ownerName"),
        verified: fields
            .get("verified")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        download_count: number_field(fields, "downloadCount"),
        current_version: number_field(fields, "currentVersion"),
        package_id,
        cover_url: cover_url(fields),
    })
}

fn relevance(query: &str, value: &str) -> i32 {
    let query = query.trim().to_lowercase();
    let value = value.trim().to_lowercase();
    if query == value {
        100
    } else if value.starts_with(&query) {
        80
    } else if value.contains(&query) {
        60
    } else if query.contains(&value) {
        40
    } else {
        0
    }
}

pub async fn search(query: &str) -> Result<Vec<HandlerCandidate>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("请输入要搜索的游戏名称。".into());
    }
    let websocket = tokio::time::timeout(Duration::from_secs(15), connect_async(HUB_WEBSOCKET))
        .await
        .map_err(|_| "连接 SplitScreen Hub 超时。".to_string())?
        .map_err(|error| format!("连接 SplitScreen Hub 失败：{error}"))?;
    let (mut socket, _) = websocket;
    let connect = json!({
        "msg": "connect",
        "version": "1",
        "support": ["1", "pre2", "pre1"]
    });
    socket
        .send(Message::Text(connect.to_string().into()))
        .await
        .map_err(|error| format!("初始化 Hub 连接失败：{error}"))?;

    let mut connected = false;
    let mut candidates = Vec::new();
    let result = tokio::time::timeout(Duration::from_secs(18), async {
        while let Some(message) = socket.next().await {
            let message = message.map_err(|error| format!("读取 Hub 响应失败：{error}"))?;
            let Message::Text(text) = message else {
                continue;
            };
            let payload: Value = serde_json::from_str(text.as_ref())
                .map_err(|error| format!("解析 Hub 响应失败：{error}"))?;
            match payload.get("msg").and_then(Value::as_str) {
                Some("connected") if !connected => {
                    connected = true;
                    let subscription = json!({
                        "msg": "sub",
                        "id": "gamedecktools-search",
                        "name": "handlers",
                        "params": [query, "trend", "down", 36, [], []]
                    });
                    socket
                        .send(Message::Text(subscription.to_string().into()))
                        .await
                        .map_err(|error| format!("订阅 Hub 搜索失败：{error}"))?;
                }
                Some("added")
                    if payload.get("collection").and_then(Value::as_str) == Some("Handlers") =>
                {
                    if let Some(fields) = payload.get("fields") {
                        let id = payload
                            .get("id")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        if let Some(candidate) = candidate_from_fields(fields, id) {
                            candidates.push(candidate);
                        }
                    }
                }
                Some("changed")
                    if payload.get("collection").and_then(Value::as_str) == Some("Handlers") =>
                {
                    let Some(fields) = payload.get("fields") else {
                        continue;
                    };
                    if let Some(id) = payload.get("id").and_then(Value::as_str) {
                        if !candidates.iter().any(|candidate| candidate.id == id) {
                            if let Some(candidate) = candidate_from_fields(fields, id) {
                                candidates.push(candidate);
                            }
                        }
                    }
                }
                Some("ready") => break,
                Some("nosub") | Some("error") => {
                    return Err(payload
                        .get("error")
                        .and_then(Value::as_str)
                        .map(|error| format!("Hub 搜索失败：{error}"))
                        .unwrap_or_else(|| "Hub 搜索失败。".into()));
                }
                _ => {}
            }
        }
        Ok(())
    })
    .await;
    match result {
        Ok(Ok(())) => {}
        Ok(Err(error)) => return Err(error),
        Err(_) if candidates.is_empty() => return Err("读取 SplitScreen Hub 搜索结果超时。".into()),
        Err(_) => {}
    }
    let _ = socket.close(None).await;

    candidates.sort_by(|left, right| {
        relevance(query, &right.game_name)
            .cmp(&relevance(query, &left.game_name))
            .then_with(|| right.verified.cmp(&left.verified))
            .then_with(|| right.download_count.cmp(&left.download_count))
            .then_with(|| left.title.cmp(&right.title))
    });
    candidates.dedup_by(|left, right| left.id == right.id);
    Ok(candidates)
}

fn validate_handler(source: &str) -> Result<(), String> {
    if source.trim().is_empty() {
        return Err("handler 文件为空。".into());
    }
    for marker in [
        "Game.ExecutableName",
        "Game.GUID",
        "Game.GameName",
        "Game.Play",
    ] {
        if !source.contains(marker) {
            return Err(format!("handler.js 缺少 {marker}，并非兼容的 Nucleus handler。"));
        }
    }
    Ok(())
}

fn safe_file_name(value: &str, fallback: &str) -> String {
    let mut clean = String::new();
    for character in value.trim().chars() {
        if character.is_control() || matches!(character, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            clean.push('_');
        } else {
            clean.push(character);
        }
    }
    let clean = clean.trim().trim_end_matches('.').trim();
    if clean.is_empty() {
        fallback.to_string()
    } else {
        clean.chars().take(100).collect()
    }
}

fn available_path(directory: &Path, base: &str) -> PathBuf {
    let initial = directory.join(format!("{base}.js"));
    if !initial.exists() {
        return initial;
    }
    for index in 2..10_000 {
        let candidate = directory.join(format!("{base} ({index}).js"));
        if !candidate.exists() {
            return candidate;
        }
    }
    directory.join(format!("{base}-{}.js", std::process::id()))
}

fn extract_handler_js(package: &[u8]) -> Result<String, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(package))
        .map_err(|error| format!("解析 Hub handler 包失败：{error}"))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("读取 Hub handler 包失败：{error}"))?;
        if entry.is_dir() {
            continue;
        }
        let file_name = Path::new(entry.name())
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if !file_name.eq_ignore_ascii_case("handler.js") {
            continue;
        }
        if entry.size() > MAX_HANDLER_BYTES as u64 {
            return Err("handler.js 超过 GameDeck 的 2 MB 限制。".into());
        }
        let mut bytes = Vec::with_capacity(entry.size() as usize);
        entry
            .read_to_end(&mut bytes)
            .map_err(|error| format!("读取 handler.js 失败：{error}"))?;
        let source = String::from_utf8(bytes)
            .map_err(|_| "handler.js 不是有效的 UTF-8 文本。".to_string())?;
        validate_handler(&source)?;
        return Ok(source);
    }
    Err("Hub 下载包中没有 handler.js。".into())
}

pub async fn download(
    candidate: &HandlerCandidate,
    download_directory: &str,
) -> Result<DownloadedHandler, String> {
    if candidate.id.is_empty() || candidate.package_id.is_empty() {
        return Err("handler 信息不完整。".into());
    }
    if candidate.current_version == 0 {
        return Err("handler 没有可下载的版本。".into());
    }
    let id = candidate.id.to_lowercase();
    let file_name = format!("handler-{id}-v{}.nc", candidate.current_version);
    let url = format!(
        "https://hub.splitscreen.me/cdn/storage/packages/{}/original/{file_name}?download=true",
        candidate.package_id
    );
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|error| format!("创建下载器失败：{error}"))?;
    let response = client
        .get(&url)
        .header(USER_AGENT, "Mozilla/5.0 GameDeckTools/0.1")
        .send()
        .await
        .map_err(|error| format!("下载 handler 失败：{error}"))?
        .error_for_status()
        .map_err(|error| format!("Hub 下载地址返回错误：{error}"))?;
    if response.content_length().unwrap_or(0) > MAX_PACKAGE_BYTES as u64 {
        return Err("handler 包超过 30 MB 限制。".into());
    }
    let package = response
        .bytes()
        .await
        .map_err(|error| format!("读取 handler 包失败：{error}"))?;
    if package.len() > MAX_PACKAGE_BYTES {
        return Err("handler 包超过 30 MB 限制。".into());
    }
    let source = extract_handler_js(&package)?;
    let directory = PathBuf::from(download_directory);
    fs::create_dir_all(&directory)
        .map_err(|error| format!("创建下载目录失败：{error}"))?;
    let base = safe_file_name(&candidate.game_name, "handler");
    let path = available_path(&directory, &base);
    fs::write(&path, source.as_bytes())
        .map_err(|error| format!("保存 handler.js 失败：{error}"))?;
    Ok(DownloadedHandler {
        path: path.to_string_lossy().into_owned(),
        game_name: candidate.game_name.clone(),
        title: candidate.title.clone(),
        version: candidate.current_version,
        verified: candidate.verified,
        page_url: candidate.page_url.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID_HANDLER: &str = r#"Hub.Handler.Version = 1;
Game.ExecutableName = "Game.exe";
Game.GUID = "Game";
Game.GameName = "Game";
Game.Play = function () {};
"#;

    #[test]
    fn validates_required_handler_markers() {
        assert!(validate_handler(VALID_HANDLER).is_ok());
        assert!(validate_handler("Game.GUID = 'x';").is_err());
    }

    #[test]
    fn sanitizes_windows_file_names() {
        assert_eq!(safe_file_name("A/B:C*?", "fallback"), "A_B_C__");
    }

    #[tokio::test]
    #[ignore = "live network smoke test"]
    async fn live_search_and_download_extracts_handler() {
        let results = search("Terraria").await.expect("live handler search");
        eprintln!(
            "Hub candidates: {:?}",
            results
                .iter()
                .map(|item| (&item.id, &item.game_name, &item.title))
                .collect::<Vec<_>>()
        );
        let candidate = results
            .iter()
            .find(|item| item.game_name.eq_ignore_ascii_case("Terraria"))
            .or_else(|| results.first())
            .cloned()
            .expect("Terraria handler");
        let directory = std::env::temp_dir().join(format!(
            "gamedecktools-handler-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let result = download(&candidate, directory.to_string_lossy().as_ref())
            .await
            .expect("live handler download");
        let source = fs::read_to_string(&result.path).expect("downloaded handler");
        assert!(source.contains("Game.Play"));
        let _ = fs::remove_dir_all(directory);
    }
}
