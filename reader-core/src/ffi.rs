//! C ABI 导出层。
//!
//! # 内存所有权约定
//! - 所有返回 `*mut c_char` 的函数，字符串由 Rust 通过 `CString::into_raw` 分配；
//! - C# 侧必须用 `Marshal.PtrToStringUTF8` 读取，并在 `finally` 中调用 `native_free_string`；
//! - **禁止** C# 侧使用 `Marshal.FreeHGlobal` 释放；
//! - 输入字符串由调用方（C#）分配，Rust 只读，不释放；
//! - 所有导出函数都用 `catch_unwind` 包裹，panic 不会跨越 FFI 边界展开。

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use crate::db;
use crate::epub_import;
use crate::error::{AppError, AppResult};
use crate::jsonutil::{err_json, ok_json, ok_null};
use crate::state;
use crate::tts;

fn to_c_string(text: String) -> *mut c_char {
    match CString::new(text) {
        Ok(value) => value.into_raw(),
        Err(_) => CString::new(err_json("INVALID_JSON", "返回数据包含非法空字符"))
            .expect("fallback json valid")
            .into_raw(),
    }
}

fn guard<F>(body: F) -> *mut c_char
where
    F: FnOnce() -> AppResult<String>,
{
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(json)) => to_c_string(json),
        Ok(Err(error)) => to_c_string(err_json(error.code, &error.message)),
        Err(_) => to_c_string(err_json("PANIC", "Rust 核心发生内部错误")),
    }
}

/// 安全读取 C 字符串；调用方保证指针在本函数期间有效。
unsafe fn read_str<'a>(ptr: *const c_char) -> AppResult<&'a str> {
    if ptr.is_null() {
        return Err(AppError::new("INVALID_ARG", "参数为空指针"));
    }
    CStr::from_ptr(ptr)
        .to_str()
        .map_err(|_| AppError::new("INVALID_ARG", "参数不是合法的 UTF-8 字符串"))
}

/// 链路检测：始终返回 42。
#[no_mangle]
pub extern "C" fn native_ping() -> i32 {
    42
}

#[no_mangle]
pub extern "C" fn native_import_book(path: *const c_char) -> *mut c_char {
    guard(move || {
        let path = unsafe { read_str(path)? };
        let app = state::state()?;
        let mut conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        let book = epub_import::import_book(&mut conn, &app.paths, Path::new(path))?;
        Ok(ok_json(&book))
    })
}

#[no_mangle]
pub extern "C" fn native_get_books() -> *mut c_char {
    guard(|| {
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        let books = db::list_books(&conn)?;
        Ok(ok_json(&books))
    })
}

#[no_mangle]
pub extern "C" fn native_get_book(book_id: *const c_char) -> *mut c_char {
    guard(move || {
        let book_id = unsafe { read_str(book_id)? };
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        let detail = db::get_book_detail(&conn, book_id)?;
        Ok(ok_json(&detail))
    })
}

#[no_mangle]
pub extern "C" fn native_get_chapter(book_id: *const c_char, index: i32) -> *mut c_char {
    guard(move || {
        let book_id = unsafe { read_str(book_id)? };
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        let chapter = db::get_chapter(&conn, book_id, index)?;
        Ok(ok_json(&chapter))
    })
}

#[no_mangle]
pub extern "C" fn native_search_book(
    book_id: *const c_char,
    query: *const c_char,
    limit: i32,
) -> *mut c_char {
    guard(move || {
        let book_id = unsafe { read_str(book_id)? };
        let query = unsafe { read_str(query)? };
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        let results = db::search_book(&conn, book_id, query, limit)?;
        Ok(ok_json(&results))
    })
}

#[no_mangle]
pub extern "C" fn native_get_toc(book_id: *const c_char) -> *mut c_char {
    guard(move || {
        let book_id = unsafe { read_str(book_id)? };
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        let toc = db::list_toc(&conn, book_id)?;
        Ok(ok_json(&toc))
    })
}

#[no_mangle]
pub extern "C" fn native_get_reader_settings() -> *mut c_char {
    guard(|| {
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        let settings = db::get_reader_settings(&conn)?;
        Ok(ok_json(&settings))
    })
}

#[no_mangle]
pub extern "C" fn native_set_reader_settings(json: *const c_char) -> *mut c_char {
    guard(move || {
        let json = unsafe { read_str(json)? };
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        let settings = db::set_reader_settings(&conn, json)?;
        Ok(ok_json(&settings))
    })
}

#[no_mangle]
pub extern "C" fn native_list_bookmarks(book_id: *const c_char) -> *mut c_char {
    guard(move || {
        let book_id = unsafe { read_str(book_id)? };
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        let bookmarks = db::list_bookmarks(&conn, book_id)?;
        Ok(ok_json(&bookmarks))
    })
}

#[no_mangle]
pub extern "C" fn native_add_bookmark(json: *const c_char) -> *mut c_char {
    guard(move || {
        let json = unsafe { read_str(json)? };
        let input: crate::models::BookmarkInput = serde_json::from_str(json)
            .map_err(|e| AppError::new("INVALID_ARG", format!("书签 JSON 无效：{e}")))?;
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        let bookmark = db::add_bookmark(&conn, &input)?;
        Ok(ok_json(&bookmark))
    })
}

#[no_mangle]
pub extern "C" fn native_delete_bookmark(id: i64) -> *mut c_char {
    guard(move || {
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        db::delete_bookmark(&conn, id)?;
        Ok(ok_null())
    })
}

#[no_mangle]
pub extern "C" fn native_delete_book(book_id: *const c_char) -> *mut c_char {    guard(move || {
        let book_id = unsafe { read_str(book_id)? };
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        db::delete_book(&conn, book_id, &app.paths)?;
        Ok(ok_null())
    })
}

#[no_mangle]
pub extern "C" fn native_save_progress(
    book_id: *const c_char,
    chapter: i32,
    offset: i32,
) -> *mut c_char {
    guard(move || {
        let book_id = unsafe { read_str(book_id)? };
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        db::save_progress(&conn, book_id, chapter, offset)?;
        Ok(ok_null())
    })
}

#[no_mangle]
pub extern "C" fn native_load_progress(book_id: *const c_char) -> *mut c_char {
    guard(move || {
        let book_id = unsafe { read_str(book_id)? };
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        let progress = db::load_progress(&conn, book_id)?;
        Ok(ok_json(&progress))
    })
}

#[no_mangle]
pub extern "C" fn native_get_tts_config() -> *mut c_char {
    guard(|| {
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        let config = tts::resolve_config(&conn, &app.paths);
        Ok(ok_json(&config))
    })
}

#[no_mangle]
pub extern "C" fn native_set_tts_config(json: *const c_char) -> *mut c_char {
    guard(move || {
        let json = unsafe { read_str(json)? };
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        let config = tts::set_config(&conn, &app.paths, json)?;
        Ok(ok_json(&config))
    })
}

#[no_mangle]
pub extern "C" fn native_list_voices() -> *mut c_char {
    guard(|| {
        let app = state::state()?;
        let conn = app
            .db
            .lock()
            .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
        let voices = tts::list_voices(&conn, &app.paths);
        Ok(ok_json(&voices))
    })
}

#[no_mangle]
pub extern "C" fn native_analyze_roles(json: *const c_char) -> *mut c_char {
    guard(move || {
        let json = unsafe { read_str(json)? };
        let input: crate::models::RoleAnalysisInput = serde_json::from_str(json)
            .map_err(|e| AppError::new("INVALID_ARG", format!("角色分析 JSON 无效：{e}")))?;
        let app = state::state()?;
        let roles = {
            let conn = app
                .db
                .lock()
                .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
            let context = input.context.clone().unwrap_or_default();
            let quote_flags = if input.quote_flags.len() == input.segments.len() {
                input.quote_flags.clone()
            } else {
                vec![false; input.segments.len()]
            };
            tts::analyze_roles(&conn, &app.paths, &input.segments, &context, &quote_flags)?
        };
        Ok(ok_json(&crate::models::RoleAnalysisDto { roles }))
    })
}

#[no_mangle]
pub extern "C" fn native_synthesize(
    text: *const c_char,
    voice_id: *const c_char,
    length_scale: f64,
) -> *mut c_char {
    guard(move || {
        let text = unsafe { read_str(text)? };
        let voice_id = unsafe { read_str(voice_id)? };
        let app = state::state()?;
        // 配置读取很快，读完立刻释放数据库锁，合成期间不阻塞进度保存。
        let config = {
            let conn = app
                .db
                .lock()
                .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;
            tts::resolve_config(&conn, &app.paths)
        };
        let result = tts::synthesize_with_config(
            &app.paths,
            &app.tts,
            &config,
            text,
            voice_id,
            length_scale,
        )?;
        Ok(ok_json(&result))
    })
}

#[no_mangle]
pub extern "C" fn native_cancel_synthesize() -> *mut c_char {
    guard(|| {
        let app = state::state()?;
        let result = tts::cancel(&app.tts);
        Ok(ok_json(&result))
    })
}

/// 启动内嵌 WebUI 服务（桌面版「浏览器版」按钮）。`port <= 0` 时使用默认 8757。
#[no_mangle]
pub extern "C" fn native_start_webui(host: *const c_char, port: i32) -> *mut c_char {
    guard(move || {
        let host = unsafe { read_str(host)? };
        let port = if port <= 0 || port > u16::MAX as i32 {
            8757
        } else {
            port as u16
        };
        let info = crate::webui::start(host, port)?;
        Ok(ok_json(&info))
    })
}

/// 停止内嵌 WebUI 服务。
#[no_mangle]
pub extern "C" fn native_stop_webui() -> *mut c_char {
    guard(|| {
        let stopped = crate::webui::stop();
        Ok(ok_json(&serde_json::json!({ "stopped": stopped })))
    })
}

/// 查询内嵌 WebUI 运行状态。
#[no_mangle]
pub extern "C" fn native_webui_status() -> *mut c_char {
    guard(|| {
        let status = match crate::webui::status() {
            Some(info) => serde_json::json!({
                "running": true,
                "host": info.host,
                "port": info.port,
                "url": info.url,
                "lanUrl": info.lan_url,
            }),
            None => serde_json::json!({ "running": false }),
        };
        Ok(ok_json(&status))
    })
}

/// 查询浏览器页面回报的朗读状态（合成进度 / 当前文字），供桌面版对话框实时显示。
#[no_mangle]
pub extern "C" fn native_webui_playback_status() -> *mut c_char {
    guard(|| {
        Ok(ok_json(&serde_json::json!({
            "playback": crate::webui::playback_json(),
        })))
    })
}

/// 释放 Rust 分配的字符串。C# 在 `finally` 中调用，传入空指针安全。
#[no_mangle]
pub extern "C" fn native_free_string(ptr: *mut c_char) {
    if ptr.is_null() {
        return;
    }
    unsafe {
        drop(CString::from_raw(ptr));
    }
}
