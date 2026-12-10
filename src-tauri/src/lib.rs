mod cover_sources;
mod gamedeck;
mod hub;
mod models;

use std::fs;

use models::{
    AutoFillCoverResult, CoverCandidate, DataRootSummary, DownloadedHandler, HandlerCandidate,
    LibraryGame, SavedCover,
};
use tauri::Manager;

#[tauri::command]
fn inspect_data_root(root: String) -> Result<DataRootSummary, String> {
    gamedeck::summarize(&root)
}

#[tauri::command]
fn list_flash_games(root: String) -> Result<Vec<LibraryGame>, String> {
    gamedeck::flash_games(&root)
}

#[tauri::command]
fn list_indie_games(root: String) -> Result<Vec<LibraryGame>, String> {
    gamedeck::indie_games(&root)
}

#[tauri::command]
fn is_game_deck_running() -> bool {
    gamedeck::game_deck_running()
}

#[tauri::command]
async fn search_covers(query: String) -> Result<Vec<CoverCandidate>, String> {
    cover_sources::search(&query).await
}

#[tauri::command]
async fn fetch_cover_preview(image_url: String, page_url: String) -> Result<String, String> {
    cover_sources::preview(&image_url, &page_url).await
}

#[tauri::command]
async fn auto_fill_covers(root: String) -> Result<AutoFillCoverResult, String> {
    gamedeck::auto_fill_covers(&root).await
}

#[tauri::command]
async fn save_cover(
    root: String,
    game_id: String,
    image_url: String,
    page_url: String,
    source: String,
) -> Result<SavedCover, String> {
    gamedeck::save_cover(&root, &game_id, &image_url, &page_url, &source).await
}

#[tauri::command]
async fn search_handlers(query: String) -> Result<Vec<HandlerCandidate>, String> {
    hub::search(&query).await
}

#[tauri::command]
async fn download_handler(
    candidate: HandlerCandidate,
    download_directory: String,
) -> Result<DownloadedHandler, String> {
    hub::download(&candidate, &download_directory).await
}

#[tauri::command]
fn default_download_directory(app: tauri::AppHandle) -> Result<String, String> {
    let directory = app
        .path()
        .document_dir()
        .map_err(|error| format!("无法获取“文档”目录：{error}"))?
        .join("GameDeckTools")
        .join("downloads");
    fs::create_dir_all(&directory)
        .map_err(|error| format!("创建默认下载目录失败：{error}"))?;
    Ok(directory.to_string_lossy().into_owned())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            inspect_data_root,
            list_flash_games,
            list_indie_games,
            is_game_deck_running,
            search_covers,
            fetch_cover_preview,
            auto_fill_covers,
            save_cover,
            search_handlers,
            download_handler,
            default_download_directory,
        ])
        .run(tauri::generate_context!())
        .expect("error while running GameDeckTools");
}
