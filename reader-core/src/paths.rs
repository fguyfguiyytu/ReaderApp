//! 应用数据目录布局。
//!
//! 默认根目录为 `%LOCALAPPDATA%\ReaderApp`，可用环境变量 `READER_APP_DATA` 覆盖（测试/调试用）。
//! 目录结构：
//! ```text
//! ReaderApp/
//! ├─ reader.db          SQLite 数据库
//! ├─ covers/            封面图片
//! ├─ piper/             Piper 运行时（piper.exe、onnxruntime.dll、espeak-ng-data）
//! ├─ voices/            *.onnx + *.onnx.json 语音模型
//! └─ tts-cache/         合成后的 WAV 缓存
//! ```

use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};

#[derive(Clone, Debug)]
pub struct AppPaths {
    pub root: PathBuf,
}

impl AppPaths {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// 按环境变量或系统默认位置构造，并确保目录存在。
    pub fn from_env() -> AppResult<Self> {
        let root = match std::env::var("READER_APP_DATA") {
            Ok(p) if !p.trim().is_empty() => PathBuf::from(p),
            _ => Self::default_root()?,
        };
        let paths = Self::new(root);
        paths.ensure_dirs()?;
        Ok(paths)
    }

    fn default_root() -> AppResult<PathBuf> {
        if let Ok(base) = std::env::var("LOCALAPPDATA") {
            if !base.trim().is_empty() {
                return Ok(PathBuf::from(base).join("ReaderApp"));
            }
        }
        let exe = std::env::current_exe()
            .map_err(|e| AppError::new("PATH", format!("无法定位程序目录：{e}")))?;
        Ok(exe
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("ReaderAppData"))
    }

    pub fn db_path(&self) -> PathBuf {
        self.root.join("reader.db")
    }

    pub fn covers_dir(&self) -> PathBuf {
        self.root.join("covers")
    }

    pub fn tts_cache_dir(&self) -> PathBuf {
        self.root.join("tts-cache")
    }

    pub fn piper_dir(&self) -> PathBuf {
        self.root.join("piper")
    }

    pub fn voices_dir(&self) -> PathBuf {
        self.root.join("voices")
    }

    pub fn ensure_dirs(&self) -> AppResult<()> {
        let dirs = [
            self.root.clone(),
            self.covers_dir(),
            self.tts_cache_dir(),
            self.piper_dir(),
            self.voices_dir(),
        ];
        for dir in dirs {
            std::fs::create_dir_all(&dir)
                .map_err(|e| AppError::new("IO", format!("无法创建目录 {}：{e}", dir.display())))?;
        }
        Ok(())
    }
}
