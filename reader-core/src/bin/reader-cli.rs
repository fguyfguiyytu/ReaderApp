//! 无界面调试/验证工具。
//!
//! 用法（在 reader-core 目录下）：
//! ```text
//! cargo run --bin reader-cli -- ping
//! cargo run --bin reader-cli -- import ..\samples\sample.epub
//! cargo run --bin reader-cli -- list
//! cargo run --bin reader-cli -- chapter <book_id> 0
//! cargo run --bin reader-cli -- voices
//! cargo run --bin reader-cli -- tts "你好，世界" zh_CN-huayan-medium 1.0
//! ```

use std::path::Path;

use reader_core::error::{AppError, AppResult};
use reader_core::jsonutil::{ok_json, ok_null};
use reader_core::{db, epub_import, state, tts};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(json) => println!("{json}"),
        Err(error) => {
            println!(
                "{}",
                reader_core::jsonutil::err_json(error.code, &error.message)
            );
            std::process::exit(1);
        }
    }
}

fn require<'a>(args: &'a [String], index: usize) -> AppResult<&'a str> {
    args.get(index)
        .map(|s| s.as_str())
        .ok_or_else(|| AppError::new("CLI_USAGE", format!("缺少第 {index} 个参数")))
}

fn parse_i32(args: &[String], index: usize) -> AppResult<i32> {
    require(args, index)?
        .parse::<i32>()
        .map_err(|_| AppError::new("CLI_USAGE", format!("参数 {index} 不是整数")))
}

fn run(args: &[String]) -> AppResult<String> {
    let app = state::state()?;
    let mut conn = app
        .db
        .lock()
        .map_err(|_| AppError::new("DB", "数据库锁已损坏"))?;

    match args.first().map(|s| s.as_str()).unwrap_or("help") {
        "ping" => Ok(ok_json(&serde_json::json!({ "pong": 42 }))),
        "import" => {
            let path = require(args, 1)?;
            let book = epub_import::import_book(&mut conn, &app.paths, Path::new(path))?;
            Ok(ok_json(&book))
        }
        "list" => {
            let books = db::list_books(&conn)?;
            Ok(ok_json(&books))
        }
        "book" => {
            let book_id = require(args, 1)?;
            let detail = db::get_book_detail(&conn, book_id)?;
            Ok(ok_json(&detail))
        }
        "chapter" => {
            let book_id = require(args, 1)?;
            let index = parse_i32(args, 2)?;
            let chapter = db::get_chapter(&conn, book_id, index)?;
            Ok(ok_json(&chapter))
        }
        "search" => {
            let book_id = require(args, 1)?;
            let query = require(args, 2)?;
            let limit = args
                .get(3)
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(50);
            let results = db::search_book(&conn, book_id, query, limit)?;
            Ok(ok_json(&results))
        }
        "toc" => {
            let book_id = require(args, 1)?;
            let toc = db::list_toc(&conn, book_id)?;
            Ok(ok_json(&toc))
        }
        "reader-settings" => {
            let settings = db::get_reader_settings(&conn)?;
            Ok(ok_json(&settings))
        }
        "set-reader-settings" => {
            let json = require(args, 1)?;
            let settings = db::set_reader_settings(&conn, json)?;
            Ok(ok_json(&settings))
        }
        "set-reader-settings-file" => {
            let path = require(args, 1)?;
            let json = std::fs::read_to_string(path)
                .map_err(|e| AppError::new("IO", format!("无法读取排版配置：{e}")))?;
            let settings = db::set_reader_settings(&conn, &json)?;
            Ok(ok_json(&settings))
        }
        "bookmarks" => {
            let book_id = require(args, 1)?;
            let items = db::list_bookmarks(&conn, book_id)?;
            Ok(ok_json(&items))
        }
        "add-bookmark" => {
            let book_id = require(args, 1)?;
            let chapter = parse_i32(args, 2)?;
            let offset = parse_i32(args, 3)?;
            let note = args.get(4).cloned();
            let input = reader_core::models::BookmarkInput {
                book_id: book_id.to_string(),
                chapter_index: chapter,
                char_offset: offset,
                note,
            };
            let bookmark = db::add_bookmark(&conn, &input)?;
            Ok(ok_json(&bookmark))
        }
        "del-bookmark" => {
            let id = require(args, 1)?
                .parse::<i64>()
                .map_err(|_| AppError::new("CLI_USAGE", "书签 id 必须是整数"))?;
            db::delete_bookmark(&conn, id)?;
            Ok(ok_null())
        }
        "save-progress" => {
            let book_id = require(args, 1)?;
            let chapter = parse_i32(args, 2)?;
            let offset = parse_i32(args, 3)?;
            db::save_progress(&conn, book_id, chapter, offset)?;
            Ok(ok_null())
        }
        "get-progress" => {
            let book_id = require(args, 1)?;
            let progress = db::load_progress(&conn, book_id)?;
            Ok(ok_json(&progress))
        }
        "delete" => {
            let book_id = require(args, 1)?;
            db::delete_book(&conn, book_id, &app.paths)?;
            Ok(ok_null())
        }
        "voices" => {
            let voices = tts::list_voices(&conn, &app.paths);
            Ok(ok_json(&voices))
        }
        "tts-config" => {
            let config = tts::resolve_config(&conn, &app.paths);
            Ok(ok_json(&config))
        }
        "set-tts-config" => {
            let json = require(args, 1)?;
            let config = tts::set_config(&conn, &app.paths, json)?;
            Ok(ok_json(&config))
        }
        "set-tts-config-file" => {
            let path = require(args, 1)?;
            let json = std::fs::read_to_string(path)
                .map_err(|e| AppError::new("IO", format!("无法读取配置文件：{e}")))?;
            let config = tts::set_config(&conn, &app.paths, &json)?;
            Ok(ok_json(&config))
        }
        "roles" => {
            let path = require(args, 1)?;
            let text = std::fs::read_to_string(path)
                .map_err(|e| AppError::new("IO", format!("无法读取角色输入：{e}")))?;
            let input: reader_core::models::RoleAnalysisInput = serde_json::from_str(&text)
                .map_err(|e| AppError::new("INVALID_ARG", format!("角色输入 JSON 无效：{e}")))?;
            let quote_flags = if input.quote_flags.len() == input.segments.len() {
                input.quote_flags.clone()
            } else {
                vec![false; input.segments.len()]
            };
            let roles = tts::analyze_roles(
                &conn,
                &app.paths,
                &input.segments,
                input.context.as_deref().unwrap_or_default(),
                &quote_flags,
            )?;
            Ok(ok_json(&reader_core::models::RoleAnalysisDto { roles }))
        }
        "tts" => {
            let text = require(args, 1)?;
            let voice = args.get(2).map(|s| s.as_str()).unwrap_or("");
            let scale = args
                .get(3)
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(1.0);
            let result = tts::synthesize(&conn, &app.paths, &app.tts, text, voice, scale)?;
            Ok(ok_json(&result))
        }
        "help" => Ok(ok_json(&serde_json::json!({
            "commands": [
                "ping", "import <epub>", "list", "book <id>", "chapter <id> <index>",
                "save-progress <id> <chapter> <offset>", "get-progress <id>", "delete <id>",
                "search <id> <query> [limit]",
                "toc <id>", "reader-settings", "set-reader-settings <json>", "set-reader-settings-file <path>",
                "bookmarks <id>", "add-bookmark <id> <chapter> <offset> [note]", "del-bookmark <id>",
                "voices", "tts-config", "set-tts-config <json>", "set-tts-config-file <path>",
                "roles <file>", "tts <text> [voice] [scale]"
            ]
        }))),
        other => Err(AppError::new("CLI_USAGE", format!("未知命令：{other}"))),
    }
}
