mod cover_sources;
mod gamedeck;
mod hub;
mod models;

use std::{
    env, fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use models::{
    AutoFillCoverResult, CoverCandidate, DataRootSummary, DownloadedHandler, HandlerCandidate,
    LibraryGame, SavedCover,
};
use serde::Serialize;
use tauri::{Manager, State};

#[derive(Clone, Default)]
struct ManagedContext {
    data_root: Option<PathBuf>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StartupContext {
    managed: bool,
    data_root: Option<String>,
}

fn parse_managed_context<I>(args: I) -> Result<ManagedContext, String>
where
    I: IntoIterator<Item = String>,
{
    let mut managed = false;
    let mut data_root = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--managed-by-gamedeck" => managed = true,
            "--data-root" => {
                let value = args
                    .next()
                    .ok_or("--data-root 缺少目录参数。")?;
                if data_root.replace(value).is_some() {
                    return Err("--data-root 只能指定一次。".into());
                }
            }
            other => return Err(format!("不支持的启动参数：{other}")),
        }
    }
    if !managed {
        if data_root.is_some() {
            return Err("--data-root 只能与 --managed-by-gamedeck 一起使用。".into());
        }
        return Ok(ManagedContext::default());
    }
    let root = data_root.ok_or("受控启动缺少 --data-root。")?;
    let root = fs::canonicalize(&root)
        .map_err(|error| format!("无法打开受控 data 目录：{error}"))?;
    gamedeck::prepare_root(root.to_string_lossy().as_ref())?;
    Ok(ManagedContext {
        data_root: Some(root),
    })
}

fn managed_root(root: &str, context: &ManagedContext) -> Result<String, String> {
    let candidate = fs::canonicalize(root)
        .map_err(|error| format!("无法打开 data 目录：{error}"))?;
    if let Some(expected) = context.data_root.as_deref() {
        if candidate != expected {
            return Err("受控会话只能访问 GameDeck 指定的 data 目录。".into());
        }
    }
    Ok(candidate.to_string_lossy().into_owned())
}

#[tauri::command]
fn startup_context(context: State<ManagedContext>) -> StartupContext {
    StartupContext {
        managed: context.data_root.is_some(),
        data_root: context
            .data_root
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned()),
    }
}

#[tauri::command]
fn inspect_data_root(
    root: String,
    context: State<ManagedContext>,
) -> Result<DataRootSummary, String> {
    gamedeck::summarize(&managed_root(&root, &context)?)
}

#[tauri::command]
fn list_flash_games(
    root: String,
    context: State<ManagedContext>,
) -> Result<Vec<LibraryGame>, String> {
    gamedeck::flash_games(&managed_root(&root, &context)?)
}

#[tauri::command]
fn list_indie_games(
    root: String,
    context: State<ManagedContext>,
) -> Result<Vec<LibraryGame>, String> {
    gamedeck::indie_games(&managed_root(&root, &context)?)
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
async fn auto_fill_covers(
    root: String,
    context: State<'_, ManagedContext>,
) -> Result<AutoFillCoverResult, String> {
    let root = managed_root(&root, &context)?;
    gamedeck::auto_fill_covers(&root, context.data_root.as_deref()).await
}

#[tauri::command]
async fn save_cover(
    root: String,
    game_id: String,
    image_url: String,
    page_url: String,
    source: String,
    context: State<'_, ManagedContext>,
) -> Result<SavedCover, String> {
    let root = managed_root(&root, &context)?;
    gamedeck::save_cover(
        &root,
        &game_id,
        &image_url,
        &page_url,
        &source,
        context.data_root.as_deref(),
    )
    .await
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
fn open_handler_download_directory(directory: String) -> Result<(), String> {
    let directory = PathBuf::from(directory);
    if !directory.is_dir() {
        return Err("handler 下载目录不存在。".into());
    }
    tauri_plugin_opener::open_path(directory, None::<&str>)
        .map_err(|error| format!("打开下载目录失败：{error}"))
}

fn executable_download_directory() -> Result<PathBuf, String> {
    let executable =
        env::current_exe().map_err(|error| format!("无法获取程序位置：{error}"))?;
    let parent = executable
        .parent()
        .ok_or("无法确定程序所在目录。")?;
    Ok(parent.join("download"))
}

fn legacy_download_directory(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .document_dir()
        .map_err(|error| format!("无法获取“文档”目录：{error}"))?
        .join("GameDeckTools")
        .join("downloads"))
}

fn ensure_writable(directory: &Path) -> Result<(), String> {
    fs::create_dir_all(directory)
        .map_err(|error| format!("创建下载目录 {} 失败：{error}", directory.display()))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let probe = directory.join(format!(
        ".gamedecktools-write-test-{}-{stamp}",
        std::process::id()
    ));
    fs::write(&probe, b"ok")
        .map_err(|error| format!("下载目录不可写：{error}"))?;
    let _ = fs::remove_file(&probe);
    Ok(())
}

fn migrate_legacy_downloads(source: &Path, destination: &Path) {
    let Ok(entries) = fs::read_dir(source) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let target = destination.join(entry.file_name());
        if !target.exists() {
            let _ = fs::copy(path, target);
        }
    }
}

fn same_path(left: &Path, right: &Path) -> bool {
    let left = left.canonicalize().unwrap_or_else(|_| left.to_path_buf());
    let right = right.canonicalize().unwrap_or_else(|_| right.to_path_buf());
    #[cfg(windows)]
    {
        left.to_string_lossy()
            .eq_ignore_ascii_case(right.to_string_lossy().as_ref())
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

#[tauri::command]
fn default_download_directory(
    app: tauri::AppHandle,
    saved_directory: Option<String>,
) -> Result<String, String> {
    let legacy = legacy_download_directory(&app)?;
    let saved = saved_directory.unwrap_or_default();
    if !saved.trim().is_empty() {
        let chosen = PathBuf::from(saved.trim());
        if !same_path(&chosen, &legacy) {
            ensure_writable(&chosen)?;
            return Ok(chosen.to_string_lossy().into_owned());
        }
    }

    let directory = executable_download_directory()?;
    ensure_writable(&directory)?;
    if directory != legacy {
        migrate_legacy_downloads(&legacy, &directory);
    }
    Ok(directory.to_string_lossy().into_owned())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let managed = match parse_managed_context(env::args().skip(1)) {
        Ok(context) => context,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    };
    tauri::Builder::default()
        .manage(managed)
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let _ = default_download_directory(app.handle().clone(), None);
            let window = app
                .get_webview_window("main")
                .ok_or("main window was not created")?;
            let icon = tauri::image::Image::from_bytes(include_bytes!(
                "../icons/128x128.png"
            ))
            .map_err(|error| format!("failed to load application icon: {error}"))?;
            window
                .set_icon(icon)
                .map_err(|error| format!("failed to set application icon: {error}"))?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            startup_context,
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
            open_handler_download_directory,
            default_download_directory,
        ])
        .run(tauri::generate_context!())
        .expect("error while running GameDeckTools");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn managed_root_fixture() -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "gamedecktools-managed-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(root.join("state")).unwrap();
        fs::create_dir_all(root.join("cache")).unwrap();
        fs::create_dir_all(root.join("covers")).unwrap();
        fs::write(root.join("state").join("config.json"), "{}").unwrap();
        root
    }

    #[test]
    fn standalone_context_has_no_managed_root() {
        let context = parse_managed_context(Vec::<String>::new()).unwrap();
        assert!(context.data_root.is_none());
    }

    #[test]
    fn managed_context_requires_and_accepts_data_root() {
        let root = managed_root_fixture();
        let context = parse_managed_context(vec![
            "--data-root".into(),
            root.to_string_lossy().into_owned(),
            "--managed-by-gamedeck".into(),
        ])
        .unwrap();
        let canonical = root.canonicalize().unwrap();
        assert_eq!(context.data_root.as_deref(), Some(canonical.as_path()));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn managed_context_rejects_incomplete_arguments() {
        assert!(parse_managed_context(vec!["--managed-by-gamedeck".into()]).is_err());
        let root = managed_root_fixture();
        assert!(parse_managed_context(vec![
            "--data-root".into(),
            root.to_string_lossy().into_owned(),
        ])
        .is_err());
        let _ = fs::remove_dir_all(root);
    }
}
