//! 拾页阅读 Rust 核心库。
//!
//! 模块划分：
//! - [`db`]：SQLite 持久化；
//! - [`epub_import`] / [`epub_struct`]：EPUB 解析与章节构造；
//! - [`tts`]：Piper 离线语音合成；
//! - [`ffi`]：C ABI 导出（供 WinUI 3 P/Invoke 调用）。

pub mod db;
pub mod epub_import;
pub mod epub_struct;
pub mod error;
pub mod ffi;
pub mod jsonutil;
pub mod models;
pub mod paths;
pub mod secret;
pub mod state;
pub mod tts;
pub mod webui;

pub use error::{AppError, AppResult};
