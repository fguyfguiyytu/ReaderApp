//! HTTP 层：请求解析、路由、JSON 响应、静态文件服务。
//!
//! - 每个请求在独立线程处理，并包一层 `catch_unwind`：任何 panic 都只让该请求返回 500，
//!   不会杀死服务。
//! - 所有 `/api/*` 请求都要求 `X-Reader-Token`；不在响应里添加任何 CORS 头。
//! - 路由手写前缀/分段匹配，不引入第三方路由库。

use std::fs;
use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::json;
use tiny_http::{Request, Response};

use crate::db;
use crate::epub_import;
use crate::error::AppError;
use crate::models::{BookmarkInput, ProgressDto, RoleAnalysisInput};
use crate::state::{self, AppState};
use crate::tts;

use super::segment;
use super::ServerConfig;

/// 请求体上限（EPUB 上传通常只有几 MB，这里给足余量并防止意外超大请求）。
const MAX_BODY_BYTES: u64 = 200 * 1024 * 1024;
/// TTS 合成并发上限（契约要求最多 3 个并发）。
const MAX_TTS_CONCURRENCY: usize = 6;

/// 数据库加锁辅助：即使之前某个请求 panic 导致锁中毒，也取出内部连接继续服务。
macro_rules! lock_db {
    ($state:expr) => {
        $state
            .db
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    };
}

/// 获取全局状态；初始化失败时直接返回 500 JSON。
macro_rules! try_state {
    () => {
        match app_state() {
            Ok(state) => state,
            Err(reply) => return reply,
        }
    };
}

fn app_state() -> Result<&'static AppState, Reply> {
    state::state().map_err(|error| Reply::app_error(&error))
}

/// 一次请求的完整响应（延迟到 catch_unwind 之后再发送，保证 panic 也能回 500）。
struct Reply {
    status: u16,
    content_type: String,
    body: Vec<u8>,
    cache_control: Option<&'static str>,
    headers: Vec<(String, String)>,
}

impl Reply {
    fn json(value: serde_json::Value) -> Self {
        Self::json_status(200, value)
    }

    fn json_status(status: u16, value: serde_json::Value) -> Self {
        let body = serde_json::to_vec(&value).unwrap_or_else(|_| {
            "{\"error\":{\"code\":\"JSON\",\"message\":\"响应序列化失败\"}}"
                .as_bytes()
                .to_vec()
        });
        Self {
            status,
            content_type: "application/json; charset=utf-8".to_string(),
            body,
            cache_control: Some("no-store"),
            headers: Vec::new(),
        }
    }

    fn error(status: u16, code: &str, message: impl AsRef<str>) -> Self {
        Self::json_status(
            status,
            json!({ "error": { "code": code, "message": message.as_ref() } }),
        )
    }

    fn app_error(error: &AppError) -> Self {
        Self::error(status_for_code(error.code), error.code, &error.message)
    }

    fn bytes(content_type: impl Into<String>, body: Vec<u8>) -> Self {
        Self {
            status: 200,
            content_type: content_type.into(),
            body,
            cache_control: None,
            headers: Vec::new(),
        }
    }

    fn into_response(self) -> Response<Cursor<Vec<u8>>> {
        let mut response = Response::from_data(self.body).with_status_code(self.status);
        if let Ok(header) =
            tiny_http::Header::from_bytes(&b"Content-Type"[..], self.content_type.as_bytes())
        {
            response = response.with_header(header);
        }
        if let Some(cache_control) = self.cache_control {
            if let Ok(header) =
                tiny_http::Header::from_bytes(&b"Cache-Control"[..], cache_control.as_bytes())
            {
                response = response.with_header(header);
            }
        }
        for (name, value) in &self.headers {
            if let Ok(header) = tiny_http::Header::from_bytes(name.as_bytes(), value.as_bytes()) {
                response = response.with_header(header);
            }
        }
        response
    }
}

/// 把 reader-core 的错误码映射成 HTTP 状态码。
fn status_for_code(code: &str) -> u16 {
    match code {
        "FORBIDDEN" => 403,
        "BOOK_NOT_FOUND" | "CHAPTER_NOT_FOUND" | "FILE_NOT_FOUND" | "AUDIO_NOT_FOUND" => 404,
        "INIT" | "DB" | "IO" | "JSON" | "TTS_STATE" => 500,
        _ => 400,
    }
}

/// 处理一个连接（由 `main` 为每个请求 spawn 一个线程调用）。
pub fn handle_request(mut request: Request, config: &ServerConfig) {
    let started = Instant::now();
    let method = request.method().as_str().to_string();
    let url = request.url().to_string();
    let log_path = url.split('?').next().unwrap_or(&url).to_string();

    let reply = match catch_unwind(AssertUnwindSafe(|| dispatch(&mut request, config))) {
        Ok(reply) => reply,
        Err(payload) => {
            eprintln!("处理请求时发生 panic：{}", panic_message(payload.as_ref()));
            Reply::error(500, "INTERNAL", "服务内部错误，请查看服务端日志")
        }
    };
    let status = reply.status;
    if let Err(error) = request.respond(reply.into_response()) {
        eprintln!("发送响应失败：{error}");
    }
    println!(
        "{} {} {} {}ms",
        method,
        log_path,
        status,
        started.elapsed().as_millis()
    );
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "未知 panic".to_string()
    }
}

fn dispatch(request: &mut Request, config: &ServerConfig) -> Reply {
    let method = request.method().as_str().to_string();
    let raw_url = request.url().to_string();
    let (raw_path, raw_query) = split_url(&raw_url);
    let is_api = raw_path == "/api" || raw_path.starts_with("/api/");
    if is_api && !token_valid(request, &config.token) {
        return Reply::error(403, "FORBIDDEN", "缺少或错误的访问令牌");
    }

    // 路径分段逐段百分号解码（避免把编码后的 "/" 当成新分段）。
    let decoded: Vec<String> = raw_path
        .split('/')
        .filter(|part| !part.is_empty())
        .map(|part| percent_decode(part, false))
        .collect();
    let parts: Vec<&str> = decoded.iter().map(String::as_str).collect();

    if parts.first().copied() == Some("api") {
        return route_api(request, &method, &parts, raw_query);
    }

    match parts.as_slice() {
        ["audio", name] => {
            if method != "GET" {
                return method_not_allowed();
            }
            // 移动端浏览器（尤其 iOS Safari）播放音频时会发 Range 请求，
            // 支持 206 分段响应能显著提高手机端播放/拖动进度条的兼容性。
            let range = request
                .headers()
                .iter()
                .find(|header| header.field.equiv("Range"))
                .map(|header| header.value.as_str().to_string());
            return handle_audio(name, range.as_deref());
        }
        ["covers", name] => {
            if method != "GET" {
                return method_not_allowed();
            }
            return handle_cover(name);
        }
        _ => {}
    }

    if method != "GET" {
        return method_not_allowed();
    }
    let relative_path = format!("/{}", decoded.join("/"));
    handle_static(&relative_path, config)
}

fn route_api(request: &mut Request, method: &str, parts: &[&str], query: &str) -> Reply {
    match parts {
        ["api", "health"] => match method {
            "GET" => handle_health(),
            _ => method_not_allowed(),
        },
        ["api", "books", "import"] => match method {
            "POST" => handle_import_book(request, query),
            _ => method_not_allowed(),
        },
        ["api", "books"] => match method {
            "GET" => handle_list_books(),
            _ => method_not_allowed(),
        },
        ["api", "books", id] => match method {
            "GET" => handle_book_detail(id),
            "DELETE" => handle_delete_book(id),
            _ => method_not_allowed(),
        },
        ["api", "books", id, "chapters", index] => match method {
            "GET" => handle_chapter(id, index),
            _ => method_not_allowed(),
        },
        ["api", "books", id, "chapters", index, "plan"] => match method {
            "GET" => handle_plan(id, index, query),
            _ => method_not_allowed(),
        },
        ["api", "books", id, "search"] => match method {
            "GET" => handle_search(id, query),
            _ => method_not_allowed(),
        },
        ["api", "books", id, "bookmarks"] => match method {
            "GET" => handle_list_bookmarks(id),
            "POST" => handle_add_bookmark(request, id),
            _ => method_not_allowed(),
        },
        ["api", "books", id, "progress"] => match method {
            "GET" => handle_get_progress(id),
            "PUT" => handle_put_progress(request, id),
            _ => method_not_allowed(),
        },
        ["api", "bookmarks", id] => match method {
            "DELETE" => handle_delete_bookmark(id),
            _ => method_not_allowed(),
        },
        ["api", "settings", "reader"] => match method {
            "GET" => handle_get_reader_settings(),
            "PUT" => handle_put_reader_settings(request),
            _ => method_not_allowed(),
        },
        ["api", "settings", "tts"] => match method {
            "GET" => handle_get_tts_settings(),
            "PUT" => handle_put_tts_settings(request),
            _ => method_not_allowed(),
        },
        ["api", "voices"] => match method {
            "GET" => handle_voices(),
            _ => method_not_allowed(),
        },
        ["api", "roles"] => match method {
            "POST" => handle_roles(request),
            _ => method_not_allowed(),
        },
        ["api", "tts"] => match method {
            "POST" => handle_tts(request),
            _ => method_not_allowed(),
        },
        ["api", "tts", "cancel"] => match method {
            "POST" => handle_tts_cancel(),
            _ => method_not_allowed(),
        },
        ["api", "webui", "status"] => match method {
            "GET" => handle_get_webui_status(),
            "POST" => handle_put_webui_status(request),
            _ => method_not_allowed(),
        },
        _ => Reply::error(404, "NOT_FOUND", "接口不存在"),
    }
}

fn method_not_allowed() -> Reply {
    Reply::error(405, "METHOD_NOT_ALLOWED", "不支持的请求方法")
}

// ---------------- 健康检查 / 书架 ----------------

fn handle_health() -> Reply {
    let state = try_state!();
    let config = {
        let conn = lock_db!(state);
        tts::resolve_config(&conn, &state.paths)
    };
    Reply::json(json!({
        "ok": true,
        "version": env!("CARGO_PKG_VERSION"),
        "provider": config.provider,
        "ttsConfigured": config.configured,
    }))
}

fn handle_list_books() -> Reply {
    let state = try_state!();
    let conn = lock_db!(state);
    match db::list_books(&conn) {
        Ok(books) => Reply::json(json!(books)),
        Err(error) => Reply::app_error(&error),
    }
}

fn handle_import_book(request: &mut Request, query: &str) -> Reply {
    let state = try_state!();
    let filename = query_param(query, "filename").unwrap_or_else(|| "upload.epub".to_string());
    let body = match read_body(request) {
        Ok(body) => body,
        Err(reply) => return reply,
    };
    if body.is_empty() {
        return Reply::error(400, "INVALID_ARG", "EPUB 文件内容为空");
    }

    let import_dir = state.paths.root.join("web-imports");
    if let Err(error) = fs::create_dir_all(&import_dir) {
        return Reply::error(500, "IO", format!("无法创建导入临时目录：{error}"));
    }
    let temp_path = import_dir.join(format!("{}-{}", unique_suffix(), safe_epub_name(&filename)));
    if let Err(error) = fs::write(&temp_path, &body) {
        return Reply::error(500, "IO", format!("保存上传的 EPUB 失败：{error}"));
    }

    let result = {
        let mut conn = lock_db!(state);
        epub_import::import_book(&mut *conn, &state.paths, &temp_path)
    };
    let _ = fs::remove_file(&temp_path);
    match result {
        Ok(book) => Reply::json(json!(book)),
        Err(error) => Reply::app_error(&error),
    }
}

fn handle_book_detail(id: &str) -> Reply {
    let state = try_state!();
    let conn = lock_db!(state);
    let book = match db::get_book_summary(&conn, id) {
        Ok(book) => book,
        Err(error) => return Reply::app_error(&error),
    };
    let detail = match db::get_book_detail(&conn, id) {
        Ok(detail) => detail,
        Err(error) => return Reply::app_error(&error),
    };
    let toc = match db::list_toc(&conn, id) {
        Ok(toc) => toc,
        Err(error) => return Reply::app_error(&error),
    };
    Reply::json(json!({
        "book": book,
        "chapters": detail.chapters,
        "toc": toc,
    }))
}

fn handle_delete_book(id: &str) -> Reply {
    let state = try_state!();
    let conn = lock_db!(state);
    match db::delete_book(&conn, id, &state.paths) {
        Ok(()) => Reply::json(json!({ "ok": true })),
        Err(error) => Reply::app_error(&error),
    }
}

fn parse_chapter_index(index: &str) -> Result<i32, Reply> {
    index
        .trim()
        .parse::<i32>()
        .map_err(|_| Reply::error(400, "INVALID_ARG", format!("章节序号无效：{index}")))
}

fn parse_book_id(id: &str) -> Result<&str, Reply> {
    if id.trim().is_empty() {
        return Err(Reply::error(400, "INVALID_ARG", "书籍 ID 不能为空"));
    }
    Ok(id)
}

fn handle_chapter(id: &str, index: &str) -> Reply {
    let book_id = match parse_book_id(id) {
        Ok(book_id) => book_id,
        Err(reply) => return reply,
    };
    let chapter_index = match parse_chapter_index(index) {
        Ok(chapter_index) => chapter_index,
        Err(reply) => return reply,
    };
    let state = try_state!();
    let conn = lock_db!(state);
    match db::get_chapter(&conn, book_id, chapter_index) {
        Ok(chapter) => Reply::json(json!(chapter)),
        Err(error) => Reply::app_error(&error),
    }
}

// ---------------- 朗读计划（文本切分 / 引号标记 / 分块 / 音色） ----------------

fn handle_plan(id: &str, index: &str, query: &str) -> Reply {
    let book_id = match parse_book_id(id) {
        Ok(book_id) => book_id,
        Err(reply) => return reply,
    };
    let chapter_index = match parse_chapter_index(index) {
        Ok(chapter_index) => chapter_index,
        Err(reply) => return reply,
    };
    let max_chars = query_usize(query, "maxChars").unwrap_or(160).clamp(1, 2000);
    let chunk_chars = query_usize(query, "chunkChars")
        .unwrap_or(180)
        .clamp(1, 5000);
    let chunk_segments = query_usize(query, "chunkSegments")
        .unwrap_or(4)
        .clamp(1, 64);
    let start_offset = query_usize(query, "startOffset").unwrap_or(0);

    let state = try_state!();
    let (chapter, config) = {
        let conn = lock_db!(state);
        let chapter = match db::get_chapter(&conn, book_id, chapter_index) {
            Ok(chapter) => chapter,
            Err(error) => return Reply::app_error(&error),
        };
        let config = tts::resolve_config(&conn, &state.paths);
        (chapter, config)
    };

    // 整章文本：段落用 \n\n 连接（与桌面版阅读页偏移一致）。
    let full_text = chapter.paragraphs.join("\n\n");
    let full_length = segment::utf16_len(&full_text);
    let offset = start_offset.min(full_length);
    let tail = segment::substring_from(&full_text, offset);
    let mut segments = segment::split_segments(&tail, max_chars);
    if offset > 0 {
        for item in &mut segments {
            item.start += offset;
        }
    }
    let quote_flags = segment::compute_quote_flags(&full_text, &segments);

    let narrator_voice = if config.provider == "mimo" {
        config.mimo_voice.clone()
    } else {
        config.default_voice_id.clone().unwrap_or_default()
    };
    let voices = if config.multi_voice && config.provider == "mimo" {
        let texts: Vec<String> = segments.iter().map(|item| item.text.clone()).collect();
        let roles = {
            let conn = lock_db!(state);
            tts::analyze_roles(&conn, &state.paths, &texts, &full_text, &quote_flags)
                .unwrap_or_else(|_| vec!["narrator".to_string(); texts.len()])
        };
        map_roles_to_voices(&roles, &narrator_voice)
    } else {
        vec![narrator_voice; segments.len()]
    };

    let chunks = segment::build_chunks(&segments, &voices, chunk_chars, chunk_segments);
    let segment_json: Vec<serde_json::Value> = segments
        .iter()
        .enumerate()
        .map(|(position, item)| {
            json!({
                "start": item.start,
                "length": item.length,
                "text": item.text,
                "quote": quote_flags.get(position).copied().unwrap_or(false),
            })
        })
        .collect();
    let chunk_json: Vec<serde_json::Value> = chunks
        .iter()
        .map(|chunk| {
            json!({
                "text": chunk.text,
                "voice": chunk.voice,
                "totalChars": chunk.total_chars,
                "segments": chunk
                    .segments
                    .iter()
                    .map(|(start, length)| json!({ "start": start, "length": length }))
                    .collect::<Vec<_>>(),
            })
        })
        .collect();

    Reply::json(json!({
        "chapterIndex": chapter.index,
        "title": chapter.title,
        "text": full_text,
        "segments": segment_json,
        "chunks": chunk_json,
    }))
}

/// 角色 → 音色映射（契约）：
/// `narrator → 当前音色`、`male/elder_male → 白桦`、`female/elder_female/child → 冰糖`。
fn map_roles_to_voices(roles: &[String], narrator_voice: &str) -> Vec<String> {
    roles
        .iter()
        .map(|role| match role.as_str() {
            "male" | "elder_male" | "elder" => "白桦".to_string(),
            "female" | "elder_female" | "child" => "冰糖".to_string(),
            _ => narrator_voice.to_string(),
        })
        .collect()
}

// ---------------- 搜索 / 书签 / 进度 ----------------

fn handle_search(id: &str, query: &str) -> Reply {
    let book_id = match parse_book_id(id) {
        Ok(book_id) => book_id,
        Err(reply) => return reply,
    };
    let keyword = query_param(query, "q").unwrap_or_default();
    let limit = query_usize(query, "limit").unwrap_or(50).clamp(1, 200);
    let state = try_state!();
    let conn = lock_db!(state);
    match db::search_book(&conn, book_id, &keyword, limit as i32) {
        Ok(results) => Reply::json(json!(results)),
        Err(error) => Reply::app_error(&error),
    }
}

fn handle_list_bookmarks(id: &str) -> Reply {
    let state = try_state!();
    let conn = lock_db!(state);
    match db::list_bookmarks(&conn, id) {
        Ok(items) => Reply::json(json!(items)),
        Err(error) => Reply::app_error(&error),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BookmarkBody {
    chapter_index: i32,
    char_offset: i32,
    #[serde(default)]
    note: Option<String>,
}

fn handle_add_bookmark(request: &mut Request, id: &str) -> Reply {
    let book_id = match parse_book_id(id) {
        Ok(book_id) => book_id,
        Err(reply) => return reply,
    };
    let body = match read_json::<BookmarkBody>(request) {
        Ok(body) => body,
        Err(reply) => return reply,
    };
    let state = try_state!();
    let conn = lock_db!(state);
    let input = BookmarkInput {
        book_id: book_id.to_string(),
        chapter_index: body.chapter_index,
        char_offset: body.char_offset,
        note: body.note,
    };
    match db::add_bookmark(&conn, &input) {
        Ok(bookmark) => Reply::json(json!(bookmark)),
        Err(error) => Reply::app_error(&error),
    }
}

fn handle_delete_bookmark(id: &str) -> Reply {
    let bookmark_id = match id.trim().parse::<i64>() {
        Ok(bookmark_id) => bookmark_id,
        Err(_) => return Reply::error(400, "INVALID_ARG", format!("书签 ID 无效：{id}")),
    };
    let state = try_state!();
    let conn = lock_db!(state);
    match db::delete_bookmark(&conn, bookmark_id) {
        Ok(()) => Reply::json(json!({ "ok": true })),
        Err(error) => Reply::app_error(&error),
    }
}

fn handle_get_progress(id: &str) -> Reply {
    let state = try_state!();
    let conn = lock_db!(state);
    match db::load_progress(&conn, id) {
        Ok(progress) => Reply::json(json!(progress)),
        Err(error) => Reply::app_error(&error),
    }
}

fn handle_put_progress(request: &mut Request, id: &str) -> Reply {
    let body = match read_json::<ProgressDto>(request) {
        Ok(body) => body,
        Err(reply) => return reply,
    };
    let state = try_state!();
    let conn = lock_db!(state);
    match db::save_progress(&conn, id, body.chapter_index, body.char_offset) {
        Ok(()) => Reply::json(json!({ "ok": true })),
        Err(error) => Reply::app_error(&error),
    }
}

// ---------------- 设置 / 音色 / 角色分析 ----------------

fn handle_get_reader_settings() -> Reply {
    let state = try_state!();
    let conn = lock_db!(state);
    match db::get_reader_settings(&conn) {
        Ok(settings) => Reply::json(json!(settings)),
        Err(error) => Reply::app_error(&error),
    }
}

fn handle_put_reader_settings(request: &mut Request) -> Reply {
    let body = match read_body(request) {
        Ok(body) => body,
        Err(reply) => return reply,
    };
    let text = String::from_utf8_lossy(&body);
    let state = try_state!();
    let conn = lock_db!(state);
    match db::set_reader_settings(&conn, &text) {
        Ok(settings) => Reply::json(json!(settings)),
        Err(error) => Reply::app_error(&error),
    }
}

fn handle_get_tts_settings() -> Reply {
    let state = try_state!();
    let conn = lock_db!(state);
    let config = tts::resolve_config(&conn, &state.paths);
    // TtsConfigDto 的明文 Key 字段带 #[serde(skip)]，这里只会输出 *_KeySet 布尔值。
    Reply::json(json!(config))
}

fn handle_put_tts_settings(request: &mut Request) -> Reply {
    let body = match read_body(request) {
        Ok(body) => body,
        Err(reply) => return reply,
    };
    let text = String::from_utf8_lossy(&body);
    let state = try_state!();
    let conn = lock_db!(state);
    match tts::set_config(&conn, &state.paths, &text) {
        Ok(config) => Reply::json(json!(config)),
        Err(error) => Reply::app_error(&error),
    }
}

fn handle_voices() -> Reply {
    let state = try_state!();
    let conn = lock_db!(state);
    let voices = tts::list_voices(&conn, &state.paths);
    Reply::json(json!(voices))
}

fn handle_roles(request: &mut Request) -> Reply {
    let body = match read_json::<RoleAnalysisInput>(request) {
        Ok(body) => body,
        Err(reply) => return reply,
    };
    let state = try_state!();
    let conn = lock_db!(state);
    let context = body.context.as_deref().unwrap_or_default();
    match tts::analyze_roles(&conn, &state.paths, &body.segments, context, &body.quote_flags) {
        Ok(roles) => Reply::json(json!({ "roles": roles })),
        Err(error) => Reply::app_error(&error),
    }
}

// ---------------- TTS 合成 ----------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TtsItem {
    text: String,
    #[serde(default)]
    voice: Option<String>,
}

#[derive(Deserialize)]
struct TtsRequestBody {
    items: Vec<TtsItem>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TtsResultDto {
    url: String,
    duration_ms: u64,
    cached: bool,
    error: Option<String>,
}

fn handle_tts(request: &mut Request) -> Reply {
    let body = match read_json::<TtsRequestBody>(request) {
        Ok(body) => body,
        Err(reply) => return reply,
    };
    if body.items.is_empty() {
        return Reply::json(json!({ "results": [] }));
    }
    let state = try_state!();

    // 先锁库取配置快照，随后释放锁再合成，避免网络请求长时间占用数据库锁。
    let config = {
        let conn = lock_db!(state);
        tts::resolve_config(&conn, &state.paths)
    };

    let total = body.items.len();
    let next_index = AtomicUsize::new(0);
    let slots: Mutex<Vec<Option<TtsResultDto>>> = Mutex::new((0..total).map(|_| None).collect());

    // Piper 是本地 CPU 合成且 reader_core 用锁串行化，多线程并发只会拿到 TTS_BUSY；
    // MiMo 走 HTTP，可安全并发。
    let max_workers = if config.provider == "piper" {
        1
    } else {
        MAX_TTS_CONCURRENCY
    };
    let workers = max_workers.min(total);
    let paths = &state.paths;
    let runtime = &state.tts;
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let index = next_index.fetch_add(1, Ordering::SeqCst);
                if index >= total {
                    break;
                }
                let item = &body.items[index];
                let voice = item.voice.as_deref().unwrap_or_default();
                let mut attempt = 0u32;
                let result = loop {
                    match tts::synthesize_with_config(
                        paths, runtime, &config, &item.text, voice, 1.0,
                    ) {
                        Ok(result) => {
                            let file_name = Path::new(&result.path)
                                .file_name()
                                .and_then(|name| name.to_str())
                                .unwrap_or_default()
                                .to_string();
                            break TtsResultDto {
                                url: format!("/audio/{file_name}"),
                                duration_ms: wav_duration_ms(Path::new(&result.path)),
                                cached: result.cached,
                                error: None,
                            };
                        }
                        Err(error) if error.code == "TTS_BUSY" && attempt < 120 => {
                            attempt += 1;
                            std::thread::sleep(std::time::Duration::from_millis(150));
                        }
                        Err(error) => {
                            break TtsResultDto {
                                url: String::new(),
                                duration_ms: 0,
                                cached: false,
                                error: Some(error.message),
                            };
                        }
                    }
                };
                if let Ok(mut slots) = slots.lock() {
                    slots[index] = Some(result);
                }
            });
        }
    });

    let slots = slots.into_inner().unwrap_or_else(|poisoned| poisoned.into_inner());
    let results: Vec<TtsResultDto> = slots
        .into_iter()
        .enumerate()
        .map(|(index, slot)| {
            slot.unwrap_or_else(|| TtsResultDto {
                url: String::new(),
                duration_ms: 0,
                cached: false,
                error: Some(format!("第 {} 项合成结果丢失", index + 1)),
            })
        })
        .collect();
    Reply::json(json!({ "results": results }))
}

fn handle_tts_cancel() -> Reply {
    let state = try_state!();
    let result = tts::cancel(&state.tts);
    Reply::json(json!(result))
}

// ---------------- WebUI 朗读状态（桌面版对话框显示） ----------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlaybackStatusInput {
    #[serde(default)]
    state: String,
    #[serde(default)]
    book_title: String,
    #[serde(default)]
    chapter_title: String,
    #[serde(default)]
    current_text: String,
    #[serde(default)]
    synth_done: i64,
    #[serde(default)]
    synth_total: i64,
    #[serde(default)]
    error: Option<String>,
}

fn handle_put_webui_status(request: &mut Request) -> Reply {
    let input = match read_json::<PlaybackStatusInput>(request) {
        Ok(input) => input,
        Err(reply) => return reply,
    };
    let updated_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let status = json!({
        "state": input.state,
        "bookTitle": input.book_title,
        "chapterTitle": input.chapter_title,
        "currentText": input.current_text,
        "synthDone": input.synth_done,
        "synthTotal": input.synth_total,
        "error": input.error,
        "updatedAt": updated_at,
    });
    crate::webui::set_playback(status.clone());
    Reply::json(json!({ "ok": true, "status": status }))
}

fn handle_get_webui_status() -> Reply {
    Reply::json(json!({ "playback": crate::webui::playback_json() }))
}

// ---------------- 音频 / 封面 ----------------

fn handle_audio(name: &str, range: Option<&str>) -> Reply {
    let Some(name) = safe_audio_name(name) else {
        return Reply::error(400, "INVALID_ARG", "音频文件名无效");
    };
    let state = try_state!();
    let path = state.paths.tts_cache_dir().join(name);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) => {
            return Reply::error(404, "AUDIO_NOT_FOUND", "音频文件不存在或已被清理");
        }
    };
    let total = bytes.len();
    let mut reply = match range.and_then(|value| parse_byte_range(value, total)) {
        Some((start, end)) => {
            let slice = bytes[start..=end].to_vec();
            let mut reply = Reply::bytes("audio/wav", slice);
            reply.status = 206;
            reply
                .headers
                .push(("Content-Range".to_string(), format!("bytes {start}-{end}/{total}")));
            reply
        }
        None => Reply::bytes("audio/wav", bytes),
    };
    reply
        .headers
        .push(("Accept-Ranges".to_string(), "bytes".to_string()));
    // 缓存文件名由音频内容哈希决定，可安全长期缓存。
    reply.cache_control = Some("public, max-age=86400");
    reply
}

/// 解析单段 `Range: bytes=start-end`；无法解析时返回 None（退回 200 全量响应）。
fn parse_byte_range(value: &str, total: usize) -> Option<(usize, usize)> {
    let spec = value.trim().strip_prefix("bytes=")?;
    if spec.contains(',') || total == 0 {
        return None;
    }
    let (start_text, end_text) = spec.split_once('-')?;
    let start_text = start_text.trim();
    let end_text = end_text.trim();
    if start_text.is_empty() {
        // bytes=-N：最后 N 字节
        let suffix: usize = end_text.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        return Some((total.saturating_sub(suffix), total - 1));
    }
    let start: usize = start_text.parse().ok()?;
    if start >= total {
        return None;
    }
    let end = if end_text.is_empty() {
        total - 1
    } else {
        end_text.parse::<usize>().ok()?.min(total - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

fn safe_audio_name(name: &str) -> Option<&str> {
    if name.is_empty() || name.len() > 200 || !name.ends_with(".wav") || name.contains("..") {
        return None;
    }
    if !name
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
    {
        return None;
    }
    Some(name)
}

fn handle_cover(name: &str) -> Reply {
    // 兼容 /covers/{bookId} 与 /covers/{bookId}.png 两种写法。
    let book_id = name.split('.').next().unwrap_or(name).trim();
    if book_id.is_empty() {
        return Reply::error(400, "INVALID_ARG", "书籍 ID 不能为空");
    }
    let state = try_state!();
    let (cover_path, lookup_error) = {
        let conn = lock_db!(state);
        match db::get_book_summary(&conn, book_id) {
            Ok(book) => (book.cover_path, None),
            Err(error) => (None, Some(error)),
        }
    };
    if let Some(error) = lookup_error {
        return Reply::app_error(&error);
    }
    let Some(cover_path) = cover_path.filter(|path| !path.trim().is_empty()) else {
        return Reply::error(404, "COVER_NOT_FOUND", "这本书没有封面");
    };
    let path = PathBuf::from(&cover_path);
    match fs::read(&path) {
        Ok(bytes) => Reply::bytes(image_content_type(&path), bytes),
        Err(_) => Reply::error(404, "COVER_NOT_FOUND", "封面文件不存在"),
    }
}

fn image_content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

// ---------------- 静态文件 ----------------

fn handle_static(path: &str, config: &ServerConfig) -> Reply {
    let Some(web_dir) = config.static_dir.as_deref() else {
        return webui_not_built();
    };
    let index_path = web_dir.join("index.html");
    if !index_path.is_file() {
        return webui_not_built();
    }
    let relative = path.trim_start_matches('/');
    if !relative.is_empty() && relative != "index.html" {
        if let Some(candidate) = safe_join(web_dir, relative) {
            if candidate.is_file() {
                return serve_file(&candidate);
            }
        }
    }
    // `/`、`/index.html` 以及未命中的 SPA 路由都返回注入 token 的 index.html。
    serve_index(&index_path, &config.token)
}

fn webui_not_built() -> Reply {
    Reply::error(
        503,
        "WEBUI_NOT_BUILT",
        "WebUI 尚未构建，请先在 web 目录执行 npm run build",
    )
}

fn serve_index(index_path: &Path, token: &str) -> Reply {
    let data = match fs::read(index_path) {
        Ok(data) => data,
        Err(error) => {
            return Reply::error(500, "IO", format!("读取 index.html 失败：{error}"));
        }
    };
    let html = String::from_utf8_lossy(&data).into_owned();
    let script = format!("<script>window.__READER_TOKEN__=\"{token}\";</script>");
    let injected = match find_head_close(&html) {
        Some(position) => format!("{}{}{}", &html[..position], script, &html[position..]),
        // 没有 </head> 的极简页面：注入到最前面，保证 token 可见。
        None => format!("{script}{html}"),
    };
    let mut reply = Reply::bytes("text/html; charset=utf-8", injected.into_bytes());
    // index.html 内联了每次启动都会变化的 token，禁止缓存。
    reply.cache_control = Some("no-store");
    reply
}

fn find_head_close(html: &str) -> Option<usize> {
    if let Some(position) = html.find("</head>") {
        return Some(position);
    }
    let bytes = html.as_bytes();
    let needle = b"</head>";
    if bytes.len() < needle.len() {
        return None;
    }
    (0..=bytes.len() - needle.len())
        .find(|&index| bytes[index..index + needle.len()].eq_ignore_ascii_case(needle))
}

fn serve_file(path: &Path) -> Reply {
    match fs::read(path) {
        Ok(bytes) => Reply::bytes(mime_for(path), bytes),
        Err(error) => Reply::error(500, "IO", format!("读取静态文件失败：{error}")),
    }
}

fn safe_join(root: &Path, relative: &str) -> Option<PathBuf> {
    let mut result = PathBuf::from(root);
    for component in Path::new(relative).components() {
        match component {
            Component::Normal(part) => result.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(result)
}

fn mime_for(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

// ---------------- 请求辅助 ----------------

fn split_url(url: &str) -> (&str, &str) {
    match url.split_once('?') {
        Some((path, query)) => (path, query),
        None => (url, ""),
    }
}

fn token_valid(request: &Request, token: &str) -> bool {
    request
        .headers()
        .iter()
        .find(|header| header.field.equiv("X-Reader-Token"))
        .map(|header| header.value.as_str().trim() == token)
        .unwrap_or(false)
}

fn content_length(request: &Request) -> u64 {
    request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Content-Length"))
        .and_then(|header| header.value.as_str().trim().parse::<u64>().ok())
        .unwrap_or(0)
}

/// 按 `Content-Length` 分块读取请求体（EPUB 上传可能有几 MB）。
fn read_body(request: &mut Request) -> Result<Vec<u8>, Reply> {
    let length = content_length(request);
    if length == 0 {
        return Ok(Vec::new());
    }
    if length > MAX_BODY_BYTES {
        return Err(Reply::error(413, "PAYLOAD_TOO_LARGE", "请求体过大"));
    }
    let capacity = length.min(8 * 1024 * 1024) as usize;
    let mut body = Vec::with_capacity(capacity);
    let mut buffer = [0u8; 64 * 1024];
    let mut remaining = length;
    let reader = request.as_reader();
    while remaining > 0 {
        let want = buffer.len().min(remaining as usize);
        match reader.read(&mut buffer[..want]) {
            Ok(0) => break,
            Ok(read) => {
                body.extend_from_slice(&buffer[..read]);
                remaining -= read as u64;
            }
            Err(error) => {
                return Err(Reply::error(
                    400,
                    "IO",
                    format!("读取请求体失败：{error}"),
                ));
            }
        }
    }
    Ok(body)
}

fn read_json<T: for<'de> Deserialize<'de>>(request: &mut Request) -> Result<T, Reply> {
    let body = read_body(request)?;
    serde_json::from_slice::<T>(&body)
        .map_err(|error| Reply::error(400, "INVALID_ARG", format!("请求 JSON 无效：{error}")))
}

fn query_param(query: &str, name: &str) -> Option<String> {
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = match pair.split_once('=') {
            Some((key, value)) => (key, value),
            None => (pair, ""),
        };
        if percent_decode(key, true) == name {
            return Some(percent_decode(value, true));
        }
    }
    None
}

fn query_usize(query: &str, name: &str) -> Option<usize> {
    query_param(query, name).and_then(|value| value.trim().parse::<usize>().ok())
}

/// 百分号解码（UTF-8）；`plus_as_space` 用于 query 的 `+` 处理。
fn percent_decode(input: &str, plus_as_space: bool) -> String {
    let bytes = input.as_bytes();
    let mut output: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
            {
                output.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        if plus_as_space && byte == b'+' {
            output.push(b' ');
        } else {
            output.push(byte);
        }
        index += 1;
    }
    String::from_utf8_lossy(&output).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// 上传文件的临时文件名：去掉目录与不安全字符，保证以 `.epub` 结尾。
fn safe_epub_name(name: &str) -> String {
    let base = name.replace('\\', "/");
    let base = base.rsplit('/').next().unwrap_or("upload.epub");
    let cleaned: String = base
        .chars()
        .filter(|ch| ch.is_alphanumeric() || matches!(ch, '.' | '-' | '_'))
        .collect();
    let mut cleaned: String = cleaned.chars().take(100).collect();
    if cleaned.chars().all(|ch| ch == '.') || cleaned.is_empty() {
        cleaned = "upload.epub".to_string();
    }
    if !cleaned.to_ascii_lowercase().ends_with(".epub") {
        cleaned.push_str(".epub");
    }
    cleaned
}

fn unique_suffix() -> String {
    static IMPORT_COUNTER: AtomicU64 = AtomicU64::new(0);
    let counter = IMPORT_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    format!("{}-{}-{}", std::process::id(), counter, nanos)
}

/// 读取 WAV 头计算时长（毫秒）；解析失败返回 0。
fn wav_duration_ms(path: &Path) -> u64 {
    let Ok(data) = fs::read(path) else {
        return 0;
    };
    wav_duration_ms_from_bytes(&data)
}

fn wav_duration_ms_from_bytes(data: &[u8]) -> u64 {
    if data.len() < 12 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return 0;
    }
    let mut position = 12usize;
    let mut byte_rate = 0u32;
    let mut data_size = 0u32;
    while position + 8 <= data.len() {
        let chunk_id = &data[position..position + 4];
        let chunk_size = u32::from_le_bytes([
            data[position + 4],
            data[position + 5],
            data[position + 6],
            data[position + 7],
        ]);
        let body_start = position + 8;
        if chunk_id == b"fmt " && chunk_size >= 16 && body_start + 16 <= data.len() {
            // fmt 块偏移 8..12 是 byte rate。
            byte_rate = u32::from_le_bytes([
                data[body_start + 8],
                data[body_start + 9],
                data[body_start + 10],
                data[body_start + 11],
            ]);
        } else if chunk_id == b"data" {
            let available = (data.len() - body_start) as u32;
            data_size = chunk_size.min(available);
            break;
        }
        let advance = chunk_size as usize + (chunk_size as usize & 1);
        position = match body_start.checked_add(advance) {
            Some(next) => next,
            None => break,
        };
    }
    if byte_rate == 0 || data_size == 0 {
        return 0;
    }
    (data_size as u64 * 1000) / byte_rate as u64
}

#[cfg(test)]
mod tests {
    use super::wav_duration_ms_from_bytes;

    /// 构造一个 16kHz/16bit/单声道、0.5 秒的极简 WAV。
    fn sample_wav() -> Vec<u8> {
        let sample_rate = 16_000u32;
        let channels = 1u16;
        let bits = 16u16;
        let byte_rate = sample_rate * channels as u32 * bits as u32 / 8;
        let data_size = byte_rate / 2; // 0.5 秒
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_size).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_size.to_le_bytes());
        out.extend(std::iter::repeat(0u8).take(data_size as usize));
        out
    }

    #[test]
    fn wav_duration_is_computed_from_header() {
        assert_eq!(wav_duration_ms_from_bytes(&sample_wav()), 500);
        assert_eq!(wav_duration_ms_from_bytes(b"not a wav"), 0);
        assert_eq!(wav_duration_ms_from_bytes(&[]), 0);
    }
}
