//! 全局状态：惰性初始化数据库连接与 TTS 运行时。

use std::sync::{Mutex, OnceLock};

use rusqlite::Connection;

use crate::db;
use crate::error::{AppError, AppResult};
use crate::paths::AppPaths;
use crate::tts::{self, TtsRuntime};

pub struct AppState {
    pub paths: AppPaths,
    pub db: Mutex<Connection>,
    pub tts: TtsRuntime,
}

static STATE: OnceLock<Result<AppState, String>> = OnceLock::new();

/// 获取全局状态；首次调用时完成目录/数据库初始化。
pub fn state() -> AppResult<&'static AppState> {
    let initialized =
        STATE.get_or_init(|| init().map_err(|error| format!("[{}] {}", error.code, error.message)));
    match initialized {
        Ok(state) => Ok(state),
        Err(message) => Err(AppError::new("INIT", message.clone())),
    }
}

fn init() -> AppResult<AppState> {
    let paths = AppPaths::from_env()?;
    let conn = db::open(&paths)?;
    // 历史明文 API Key 迁移为 DPAPI 密文；失败不影响启动（读取时仍兼容明文）。
    let _ = tts::migrate_secrets(&conn);
    tts::cleanup_cache(&paths);
    Ok(AppState {
        paths,
        db: Mutex::new(conn),
        tts: TtsRuntime::new(),
    })
}
