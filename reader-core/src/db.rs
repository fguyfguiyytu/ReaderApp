//! SQLite 持久化（使用系统自带的 winsqlite3.dll，无需本地编译 SQLite）。
//!
//! 所有权：`Connection` 由 `AppState` 中的 `Mutex` 持有，所有访问都必须先加锁。

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult};
use crate::models::*;
use crate::paths::AppPaths;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS books (
    id            TEXT PRIMARY KEY,
    title         TEXT NOT NULL,
    author        TEXT,
    language      TEXT,
    identifier    TEXT,
    cover_path    TEXT,
    source_path   TEXT,
    chapter_count INTEGER NOT NULL,
    added_at      TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS chapters (
    book_id    TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    idx        INTEGER NOT NULL,
    title      TEXT NOT NULL,
    content    TEXT NOT NULL,
    char_count INTEGER NOT NULL,
    PRIMARY KEY (book_id, idx)
);

CREATE TABLE IF NOT EXISTS reading_progress (
    book_id       TEXT PRIMARY KEY REFERENCES books(id) ON DELETE CASCADE,
    chapter_index INTEGER NOT NULL,
    char_offset   INTEGER NOT NULL DEFAULT 0,
    updated_at    TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS bookmarks (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    book_id       TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    chapter_index INTEGER NOT NULL,
    char_offset   INTEGER NOT NULL,
    note          TEXT,
    created_at    TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS chapter_anchors (
    book_id       TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    chapter_index INTEGER NOT NULL,
    label         TEXT NOT NULL,
    char_offset   INTEGER NOT NULL,
    PRIMARY KEY (book_id, chapter_index, label)
);

CREATE INDEX IF NOT EXISTS idx_chapters_book ON chapters(book_id);
CREATE INDEX IF NOT EXISTS idx_bookmarks_book ON bookmarks(book_id, chapter_index);
CREATE INDEX IF NOT EXISTS idx_anchors_book ON chapter_anchors(book_id, chapter_index);
"#;

/// 打开（必要时创建）数据库并建表。
pub fn open(paths: &AppPaths) -> AppResult<Connection> {
    paths.ensure_dirs()?;
    let conn = Connection::open(paths.db_path()).map_err(|e| {
        AppError::new(
            "DB",
            format!("无法打开数据库 {}：{e}", paths.db_path().display()),
        )
    })?;
    let _ = conn.busy_timeout(std::time::Duration::from_secs(5));
    let _ = conn.pragma_update(None, "journal_mode", "WAL");
    let _ = conn.pragma_update(None, "foreign_keys", "ON");
    conn.execute_batch(SCHEMA)?;
    Ok(conn)
}

fn progress_percent(last_chapter: i32, chapter_count: i32) -> i32 {
    if chapter_count <= 0 {
        return 0;
    }
    let last = last_chapter.clamp(0, chapter_count);
    ((last as f64 / chapter_count as f64) * 100.0).round() as i32
}

const BOOK_SELECT: &str = "SELECT b.id, b.title, b.author, b.cover_path, b.chapter_count, \
     b.language, b.added_at, COALESCE(p.chapter_index, 0) \
     FROM books b LEFT JOIN reading_progress p ON p.book_id = b.id ";

/// 书架列表（含最近阅读章节）。
pub fn list_books(conn: &Connection) -> AppResult<Vec<BookDto>> {
    let sql = format!("{BOOK_SELECT} ORDER BY b.added_at DESC, b.rowid DESC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |row| {
        let chapter_count: i32 = row.get(4)?;
        let last: i32 = row.get(7)?;
        Ok(BookDto {
            id: row.get(0)?,
            title: row.get(1)?,
            author: row.get(2)?,
            cover_path: row.get(3)?,
            chapter_count,
            language: row.get(5)?,
            added_at: row.get(6)?,
            last_chapter_index: last,
            progress_percent: progress_percent(last, chapter_count),
        })
    })?;
    let mut books = Vec::new();
    for book in rows {
        books.push(book?);
    }
    Ok(books)
}

/// 单本书摘要（导入后、书架刷新时使用）。
pub fn get_book_summary(conn: &Connection, book_id: &str) -> AppResult<BookDto> {
    let sql = format!("{BOOK_SELECT} WHERE b.id = ?1");
    conn.query_row(&sql, params![book_id], |row| {
        let chapter_count: i32 = row.get(4)?;
        let last: i32 = row.get(7)?;
        Ok(BookDto {
            id: row.get(0)?,
            title: row.get(1)?,
            author: row.get(2)?,
            cover_path: row.get(3)?,
            chapter_count,
            language: row.get(5)?,
            added_at: row.get(6)?,
            last_chapter_index: last,
            progress_percent: progress_percent(last, chapter_count),
        })
    })
    .optional()?
    .ok_or_else(|| AppError::new("BOOK_NOT_FOUND", "书籍不存在或已被删除"))
}

/// 书籍详情 + 章节目录（不含正文）。
pub fn get_book_detail(conn: &Connection, book_id: &str) -> AppResult<BookDetailDto> {
    let summary = get_book_summary(conn, book_id)?;
    let mut stmt = conn
        .prepare("SELECT idx, title, char_count FROM chapters WHERE book_id = ?1 ORDER BY idx")?;
    let rows = stmt.query_map(params![book_id], |row| {
        Ok(ChapterSummaryDto {
            index: row.get(0)?,
            title: row.get(1)?,
            char_count: row.get(2)?,
        })
    })?;
    let mut chapters = Vec::new();
    for row in rows {
        chapters.push(row?);
    }
    Ok(BookDetailDto {
        id: summary.id,
        title: summary.title,
        author: summary.author,
        cover_path: summary.cover_path,
        language: summary.language,
        chapters,
    })
}

/// 某章正文（段落数组）。
pub fn get_chapter(conn: &Connection, book_id: &str, index: i32) -> AppResult<ChapterDto> {
    let row = conn
        .query_row(
            "SELECT idx, title, content, char_count FROM chapters WHERE book_id = ?1 AND idx = ?2",
            params![book_id, index],
            |row| {
                Ok((
                    row.get::<_, i32>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i32>(3)?,
                ))
            },
        )
        .optional()?;
    let (idx, title, content, char_count) = row.ok_or_else(|| {
        AppError::new(
            "CHAPTER_NOT_FOUND",
            format!("章节不存在（book={book_id}, index={index}）"),
        )
    })?;
    let paragraphs: Vec<String> = content
        .split('\n')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();
    Ok(ChapterDto {
        index: idx,
        title,
        paragraphs,
        char_count,
    })
}

/// 在整本书里搜索文本（中文/英文/数字）。
///
/// 返回的 `char_offset` 使用阅读页的坐标系：段落之间用两个换行连接，
/// 与 `ReaderPage` 里的 `_offsets` 保持一致，便于直接跳转和高亮。
pub fn search_book(
    conn: &Connection,
    book_id: &str,
    query: &str,
    limit: i32,
) -> AppResult<Vec<SearchResultDto>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let limit = limit.clamp(1, 200) as usize;
    let query_lower = query.to_lowercase();
    let query_chars = query.chars().count();
    let mut results = Vec::new();

    // 先匹配章节标题，再匹配正文。
    {
        let mut title_stmt =
            conn.prepare("SELECT idx, title FROM chapters WHERE book_id = ?1 ORDER BY idx")?;
        let title_rows = title_stmt.query_map(params![book_id], |row| {
            Ok((row.get::<_, i32>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in title_rows {
            let (chapter_index, title) = row?;
            if results.len() >= limit {
                break;
            }
            if title.to_lowercase().contains(&query_lower) {
                results.push(SearchResultDto {
                    chapter_index,
                    chapter_title: title.clone(),
                    char_offset: 0,
                    match_length: query_chars as i32,
                    snippet: format!("标题命中：{title}"),
                    match_in_title: true,
                });
            }
        }
    }
    if results.len() >= limit {
        return Ok(results);
    }

    let mut stmt = conn.prepare(
        "SELECT idx, title, content FROM chapters WHERE book_id = ?1 ORDER BY idx",
    )?;
    let rows = stmt.query_map(params![book_id], |row| {
        Ok((
            row.get::<_, i32>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;

    for row in rows {
        let (chapter_index, chapter_title, content) = row?;
        let normalized = content
            .split('\n')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let haystack = normalized.to_lowercase();
        let mut search_from = 0usize;
        while results.len() < limit {
            let Some(relative) = haystack[search_from..].find(&query_lower) else {
                break;
            };
            let byte_offset = search_from + relative;
            let char_offset = normalized[..byte_offset].chars().count();
            let chars: Vec<char> = normalized.chars().collect();
            let snippet_start = char_offset.saturating_sub(18);
            let snippet_end = (char_offset + query_chars + 18).min(chars.len());
            let mut snippet: String = chars[snippet_start..snippet_end].iter().collect();
            snippet = snippet
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if snippet_start > 0 {
                snippet.insert(0, '…');
            }
            if snippet_end < chars.len() {
                snippet.push('…');
            }
            results.push(SearchResultDto {
                chapter_index,
                chapter_title: chapter_title.clone(),
                char_offset: char_offset as i32,
                match_length: query_chars as i32,
                snippet,
                match_in_title: false,
            });
            search_from = byte_offset + query_lower.len().max(1);
            if search_from >= haystack.len() {
                break;
            }
        }
        if results.len() >= limit {
            break;
        }
    }
    Ok(results)
}

pub fn book_exists(conn: &Connection, book_id: &str) -> AppResult<bool> {    let count: i32 = conn.query_row(
        "SELECT COUNT(*) FROM books WHERE id = ?1",
        params![book_id],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

fn chapter_count(conn: &Connection, book_id: &str) -> AppResult<i32> {
    conn.query_row(
        "SELECT chapter_count FROM books WHERE id = ?1",
        params![book_id],
        |row| row.get(0),
    )
    .optional()?
    .ok_or_else(|| AppError::new("BOOK_NOT_FOUND", "书籍不存在或已被删除"))
}

/// 保存阅读进度（chapter 自动夹取，offset 不允许为负）。
pub fn save_progress(conn: &Connection, book_id: &str, chapter: i32, offset: i32) -> AppResult<()> {
    let count = chapter_count(conn, book_id)?;
    let chapter = if count <= 0 {
        0
    } else {
        chapter.clamp(0, count - 1)
    };
    let offset = offset.max(0);
    conn.execute(
        "INSERT OR REPLACE INTO reading_progress (book_id, chapter_index, char_offset, updated_at) \
         VALUES (?1, ?2, ?3, datetime('now'))",
        params![book_id, chapter, offset],
    )?;
    Ok(())
}

/// 读取阅读进度；无记录返回 (0,0)。
pub fn load_progress(conn: &Connection, book_id: &str) -> AppResult<ProgressDto> {
    let row = conn
        .query_row(
            "SELECT chapter_index, char_offset FROM reading_progress WHERE book_id = ?1",
            params![book_id],
            |row| Ok((row.get::<_, i32>(0)?, row.get::<_, i32>(1)?)),
        )
        .optional()?;
    Ok(match row {
        Some((chapter_index, char_offset)) => ProgressDto {
            chapter_index,
            char_offset,
        },
        None => ProgressDto::default(),
    })
}

/// 删除书籍（级联删除章节/进度），并清理封面文件。
pub fn delete_book(conn: &Connection, book_id: &str, paths: &AppPaths) -> AppResult<()> {
    let cover: Option<String> = conn
        .query_row(
            "SELECT cover_path FROM books WHERE id = ?1",
            params![book_id],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    if cover.is_none() && !book_exists(conn, book_id)? {
        return Err(AppError::new("BOOK_NOT_FOUND", "书籍不存在或已被删除"));
    }
    conn.execute("DELETE FROM books WHERE id = ?1", params![book_id])?;
    if let Some(cover) = cover {
        if !cover.trim().is_empty() {
            let _ = std::fs::remove_file(cover);
        }
    }
    let _ = paths;
    Ok(())
}

pub fn get_setting(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    let value = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    Ok(value)
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
        params![key, value],
    )?;
    Ok(())
}

pub const READER_SETTINGS_KEY: &str = "reader.settings";

/// 读取阅读排版设置（缺失字段用默认值补齐）。
pub fn get_reader_settings(conn: &Connection) -> AppResult<ReaderSettingsDto> {
    let raw = get_setting(conn, READER_SETTINGS_KEY)?;
    let mut settings = ReaderSettingsDto::default();
    if let Some(raw) = raw {
        if let Ok(parsed) = serde_json::from_str::<ReaderSettingsDto>(&raw) {
            settings = parsed;
        }
    }
    normalize_reader_settings(&mut settings);
    Ok(settings)
}

pub fn set_reader_settings(conn: &Connection, json: &str) -> AppResult<ReaderSettingsDto> {
    let mut settings: ReaderSettingsDto = serde_json::from_str(json)
        .map_err(|e| AppError::new("INVALID_ARG", format!("排版设置 JSON 无效：{e}")))?;
    normalize_reader_settings(&mut settings);
    let text = serde_json::to_string(&settings)
        .map_err(|e| AppError::new("JSON", format!("排版设置序列化失败：{e}")))?;
    set_setting(conn, READER_SETTINGS_KEY, &text)?;
    Ok(settings)
}

fn normalize_reader_settings(settings: &mut ReaderSettingsDto) {
    let font = settings.font_family.trim();
    settings.font_family = if font.is_empty() {
        "Microsoft YaHei UI".to_string()
    } else {
        font.to_string()
    };
    settings.font_size = settings.font_size.clamp(14.0, 32.0);
    settings.line_height = settings.line_height.clamp(settings.font_size * 1.3, settings.font_size * 2.4);
    settings.margin = settings.margin.clamp(0.0, 160.0);
    let theme = settings.theme.trim().to_ascii_lowercase();
    settings.theme = match theme.as_str() {
        "light" | "sepia" | "dark" => theme,
        _ => "dark".to_string(),
    };
}

/// 书签列表（含章节标题，按章节与位置排序）。
pub fn list_bookmarks(conn: &Connection, book_id: &str) -> AppResult<Vec<BookmarkDto>> {
    let mut stmt = conn.prepare(
        "SELECT m.id, m.book_id, m.chapter_index, COALESCE(c.title, ''), m.char_offset, \
         m.note, m.created_at \
         FROM bookmarks m LEFT JOIN chapters c ON c.book_id = m.book_id AND c.idx = m.chapter_index \
         WHERE m.book_id = ?1 ORDER BY m.chapter_index, m.char_offset, m.id",
    )?;
    let rows = stmt.query_map(params![book_id], |row| {
        Ok(BookmarkDto {
            id: row.get(0)?,
            book_id: row.get(1)?,
            chapter_index: row.get(2)?,
            chapter_title: row.get(3)?,
            char_offset: row.get(4)?,
            note: row.get(5)?,
            created_at: row.get(6)?,
        })
    })?;
    let mut items = Vec::new();
    for row in rows {
        items.push(row?);
    }
    Ok(items)
}

pub fn add_bookmark(conn: &Connection, input: &BookmarkInput) -> AppResult<BookmarkDto> {
    let count = chapter_count(conn, &input.book_id)?;
    let chapter_index = input.chapter_index.clamp(0, (count - 1).max(0));
    let note = input
        .note
        .clone()
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty());
    // 同一位置重复添加时更新备注，避免出现重复书签。
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM bookmarks WHERE book_id = ?1 AND chapter_index = ?2 AND char_offset = ?3",
            params![input.book_id, chapter_index, input.char_offset.max(0)],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        conn.execute(
            "UPDATE bookmarks SET note = ?1 WHERE id = ?2",
            params![note, id],
        )?;
    } else {
        conn.execute(
            "INSERT INTO bookmarks (book_id, chapter_index, char_offset, note) VALUES (?1, ?2, ?3, ?4)",
            params![
                input.book_id,
                chapter_index,
                input.char_offset.max(0),
                note
            ],
        )?;
    }
    let id = existing.unwrap_or_else(|| conn.last_insert_rowid());
    conn.query_row(
        "SELECT m.id, m.book_id, m.chapter_index, COALESCE(c.title, ''), m.char_offset, m.note, m.created_at \
         FROM bookmarks m LEFT JOIN chapters c ON c.book_id = m.book_id AND c.idx = m.chapter_index \
         WHERE m.id = ?1",
        params![id],
        |row| {
            Ok(BookmarkDto {
                id: row.get(0)?,
                book_id: row.get(1)?,
                chapter_index: row.get(2)?,
                chapter_title: row.get(3)?,
                char_offset: row.get(4)?,
                note: row.get(5)?,
                created_at: row.get(6)?,
            })
        },
    )
    .map_err(|e| AppError::new("DB", format!("读取书签失败：{e}")))
}

pub fn delete_bookmark(conn: &Connection, id: i64) -> AppResult<()> {
    conn.execute("DELETE FROM bookmarks WHERE id = ?1", params![id])?;
    Ok(())
}

/// 目录（章节 + 章节内锚点），锚点使用缩进的 displayLabel。
pub fn list_toc(conn: &Connection, book_id: &str) -> AppResult<Vec<TocItemDto>> {
    let mut items = Vec::new();
    let mut chapters = conn.prepare(
        "SELECT idx, title FROM chapters WHERE book_id = ?1 ORDER BY idx",
    )?;
    let rows = chapters.query_map(params![book_id], |row| {
        Ok((row.get::<_, i32>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut anchors: std::collections::HashMap<i32, Vec<(String, i32)>> = Default::default();
    {
        let mut anchor_stmt = conn.prepare(
            "SELECT chapter_index, label, char_offset FROM chapter_anchors \
             WHERE book_id = ?1 ORDER BY chapter_index, char_offset, label",
        )?;
        let anchor_rows = anchor_stmt.query_map(params![book_id], |row| {
            Ok((
                row.get::<_, i32>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i32>(2)?,
            ))
        })?;
        for row in anchor_rows {
            let (chapter_index, label, offset) = row?;
            anchors
                .entry(chapter_index)
                .or_default()
                .push((label, offset));
        }
    }
    for row in rows {
        let (idx, title) = row?;
        items.push(TocItemDto {
            label: title.clone(),
            display_label: title.clone(),
            chapter_index: idx,
            char_offset: 0,
            is_anchor: false,
        });
        if let Some(list) = anchors.get(&idx) {
            for (label, offset) in list {
                items.push(TocItemDto {
                    label: label.clone(),
                    display_label: format!("    · {label}"),
                    chapter_index: idx,
                    char_offset: *offset,
                    is_anchor: true,
                });
            }
        }
    }
    Ok(items)
}

/// 保存章节内锚点（导入时调用）。
pub fn save_anchors(
    conn: &Connection,
    book_id: &str,
    anchors: &[(i32, String, i32)],
) -> AppResult<()> {
    let mut stmt = conn.prepare(
        "INSERT OR REPLACE INTO chapter_anchors (book_id, chapter_index, label, char_offset) \
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    for (chapter_index, label, char_offset) in anchors {
        stmt.execute(params![book_id, chapter_index, label, char_offset])?;
    }
    Ok(())
}
