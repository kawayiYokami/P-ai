use tauri::State;

use super::store::load_custom_themes;
use super::types::ThemeCustomPayload;
use crate::{app_layout_theme_dir, offload_blocking, AppState};

/// 只读加载数据根目录下的全部自定义主题；目录不存在时返回空数组，不创建目录。
#[tauri::command]
pub(crate) async fn pai_theme_load_custom(
    state: State<'_, AppState>,
) -> Result<Vec<ThemeCustomPayload>, String> {
    let app_state = state.inner().clone();
    offload_blocking("pai_theme_load_custom", move || {
        let theme_root = app_layout_theme_dir(&app_state.data_path);
        Ok(load_custom_themes(&theme_root))
    })
    .await
}

/// 打开数据根下的主题目录，返回它的绝对路径。
///
/// 目录不存在时先建出来：用户点这个按钮就是要往里放主题，给他一个空目录
/// 比报「目录不存在」有用。
#[tauri::command]
pub(crate) async fn pai_theme_open_dir(state: State<'_, AppState>) -> Result<String, String> {
    let app_state = state.inner().clone();
    offload_blocking("pai_theme_open_dir", move || {
        let theme_root = app_layout_theme_dir(&app_state.data_path);
        std::fs::create_dir_all(&theme_root).map_err(|err| format!("创建主题目录失败：{err}"))?;
        tauri_plugin_opener::open_path(&theme_root, None::<&str>)
            .map_err(|err| format!("打开主题目录失败：{err}"))?;
        Ok(theme_root.to_string_lossy().to_string())
    })
    .await
}
