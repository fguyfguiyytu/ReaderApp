//! EPUB 导入：解析元数据、章节正文、目录标题与封面，并写入数据库。

use std::collections::HashMap;
use std::path::Path;

use epub_parser::Epub;
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::db;
use crate::epub_struct::{self, EpubStructure};
use crate::error::{AppError, AppResult};
use crate::models::BookDto;
use crate::paths::AppPaths;

/// 导入一本 EPUB。重复导入（同一 identifier 或同一源路径）直接返回已有记录。
pub fn import_book(conn: &mut Connection, paths: &AppPaths, path: &Path) -> AppResult<BookDto> {
    if !path.is_file() {
        return Err(AppError::new(
            "FILE_NOT_FOUND",
            format!("文件不存在：{}", path.display()),
        ));
    }
    let epub = Epub::parse(path)
        .map_err(|e| AppError::new("EPUB_PARSE", format!("无法解析 EPUB：{e}")))?;
    let structure = epub_struct::parse(path);
    let source_path = path.to_string_lossy().to_string();
    let identifier = epub
        .metadata
        .identifier
        .clone()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if let Some(existing) = find_existing(conn, &source_path, identifier.as_deref())? {
        return db::get_book_summary(conn, &existing);
    }

    let title = epub
        .metadata
        .title
        .clone()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| file_title(path));
    let author = epub
        .metadata
        .author
        .clone()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let language = epub
        .metadata
        .language
        .clone()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let all_titles = build_all_titles(&epub, structure.as_ref());
    let mut chapters: Vec<(String, String, i32)> = Vec::new();
    let mut spine_to_chapter: Vec<usize> = Vec::new();
    for (page, title) in epub.pages.iter().zip(all_titles.into_iter()) {
        let content = normalize_content(&page.content);
        if content.is_empty() {
            continue;
        }
        let char_count = content.chars().count() as i32;
        spine_to_chapter.push(chapters.len());
        chapters.push((title, content, char_count));
    }
    if chapters.is_empty() {
        return Err(AppError::new(
            "EPUB_EMPTY",
            "这本 EPUB 中没有可读取的文本内容",
        ));
    }

    let book_id = Uuid::new_v4().to_string();
    let cover_path = match write_cover(&epub, structure.as_ref(), paths, &book_id) {
        Ok(path) => path,
        Err(_) => None,
    };

    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO books (id, title, author, language, identifier, cover_path, source_path, chapter_count) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            book_id,
            title,
            author,
            language,
            identifier,
            cover_path,
            source_path,
            chapters.len() as i32
        ],
    )?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO chapters (book_id, idx, title, content, char_count) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for (idx, (chapter_title, content, char_count)) in chapters.iter().enumerate() {
            stmt.execute(params![
                book_id,
                idx as i32,
                chapter_title,
                content,
                char_count
            ])?;
        }
    }
    tx.commit()?;

    // 章节内锚点（导入后在事务外单独写入，失败不影响导入）。
    if let Some(structure) = structure.as_ref() {
        let anchors = collect_anchors(path, structure, &chapters, &spine_to_chapter);
        if !anchors.is_empty() {
            let _ = db::save_anchors(conn, &book_id, &anchors);
        }
    }

    db::get_book_summary(conn, &book_id)
}

/// 把目录里带 `#fragment` 的条目映射到章节内的字符偏移。
///
/// 做法：读取该章节的 XHTML，取出锚点元素（`id=fragment`）内部文本，
/// 再到章节正文（段落间双换行）里定位这段文字；定位失败时退回目录标题文本。
fn collect_anchors(
    path: &Path,
    structure: &EpubStructure,
    chapters: &[(String, String, i32)],
    spine_to_chapter: &[usize],
) -> Vec<(i32, String, i32)> {
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let Ok(mut zip) = zip::ZipArchive::new(file) else {
        return Vec::new();
    };
    let mut out: Vec<(i32, String, i32)> = Vec::new();
    for entry in &structure.toc {
        let Some((_, fragment)) = entry.href.split_once('#') else {
            continue;
        };
        let fragment = fragment.trim();
        if fragment.is_empty() || entry.label.trim().is_empty() {
            continue;
        }
        let Some(spine_index) = structure.spine_index(&entry.zip_href) else {
            continue;
        };
        if structure.spine_hrefs.len() != spine_to_chapter.len() {
            continue;
        }
        let Some(&chapter_index) = spine_to_chapter.get(spine_index) else {
            continue;
        };
        let Some((_, content, _)) = chapters.get(chapter_index) else {
            continue;
        };
        let text = content.replace('\n', "\n\n");
        let mut located: Option<usize> = None;
        if let Some(href) = structure.spine_hrefs.get(spine_index) {
            if let Some(html) = read_zip_text(&mut zip, href) {
                if let Some(inner) = element_text_by_id(&html, fragment) {
                    if let Some(offset) = locate_in_text(&text, &inner) {
                        located = Some(offset);
                    }
                }
            }
        }
        if located.is_none() {
            located = locate_in_text(&text, entry.label.trim());
        }
        let Some(offset) = located else {
            continue;
        };
        let label = entry.label.trim().to_string();
        if out
            .iter()
            .any(|(chapter, existing, _)| *chapter == chapter_index as i32 && *existing == label)
        {
            continue;
        }
        out.push((chapter_index as i32, label, offset as i32));
    }
    out
}

fn read_zip_text(zip: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    use std::io::Read as _;
    let mut file = zip.by_name(name).ok()?;
    let mut buf = String::new();
    file.read_to_string(&mut buf).ok()?;
    Some(buf)
}

/// 取 `id == target` 的元素内部纯文本。
fn element_text_by_id(html: &str, target: &str) -> Option<String> {
    use quick_xml::events::Event;
    use quick_xml::Reader;
    let mut reader = Reader::from_str(html);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();
    let mut depth = 0usize;
    let mut collecting = false;
    let mut text = String::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                if collecting {
                    depth += 1;
                } else {
                    let id = e
                        .attributes()
                        .with_checks(false)
                        .flatten()
                        .find(|a| a.key.local_name().as_ref() == b"id")
                        .and_then(|a| a.unescape_value().ok())
                        .map(|v| v.into_owned());
                    if id.as_deref() == Some(target) {
                        collecting = true;
                        depth = 1;
                    }
                }
            }
            Ok(Event::End(_)) => {
                if collecting {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        break;
                    }
                }
            }
            Ok(Event::Text(e)) => {
                if collecting {
                    if let Ok(value) = e.unescape() {
                        text.push_str(value.as_ref());
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    let cleaned = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

fn locate_in_text(haystack: &str, needle: &str) -> Option<usize> {
    let needle = needle.trim();
    if needle.is_empty() {
        return None;
    }
    let chars: Vec<char> = needle.chars().collect();
    for take in [chars.len(), 24, 16, 12, 8].into_iter() {
        if take == 0 || take > chars.len() {
            continue;
        }
        let probe: String = chars.iter().take(take).collect();
        if let Some(index) = haystack.find(&probe) {
            return Some(haystack[..index].chars().count());
        }
    }
    None
}

fn find_existing(
    conn: &Connection,
    source_path: &str,
    identifier: Option<&str>,
) -> AppResult<Option<String>> {
    if let Some(identifier) = identifier {
        let found = conn
            .query_row(
                "SELECT id FROM books WHERE identifier = ?1 LIMIT 1",
                params![identifier],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        if found.is_some() {
            return Ok(found);
        }
    }
    let found = conn
        .query_row(
            "SELECT id FROM books WHERE source_path = ?1 LIMIT 1",
            params![source_path],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    Ok(found)
}

fn file_title(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("未命名书籍")
        .to_string()
}

fn normalize_content(content: &str) -> String {
    content
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn build_all_titles(epub: &Epub, structure: Option<&EpubStructure>) -> Vec<String> {
    let page_count = epub.pages.len();
    let mut titles: Vec<Option<String>> = vec![None; page_count];

    // 方案 1：OPF spine 与 epub-parser 页数一致时，按 zip 路径精确映射。
    if let Some(structure) = structure {
        if structure.spine_hrefs.len() == page_count {
            let mut by_spine: HashMap<usize, (String, bool)> = HashMap::new();
            for entry in &structure.toc {
                if entry.label.trim().is_empty() {
                    continue;
                }
                if let Some(index) = structure.spine_index(&entry.zip_href) {
                    let has_anchor = entry.href.contains('#');
                    match by_spine.get(&index) {
                        None => {
                            by_spine.insert(index, (entry.label.trim().to_string(), has_anchor));
                        }
                        Some((_, true)) if !has_anchor => {
                            by_spine.insert(index, (entry.label.trim().to_string(), false));
                        }
                        _ => {}
                    }
                }
            }
            for (index, page) in epub.pages.iter().enumerate() {
                if let Some((label, _)) = by_spine.get(&index) {
                    titles[page.index] = Some(label.clone());
                }
            }
        }
    }

    // 方案 2：目录项数量与页数一致时按顺序对应。
    if titles.iter().all(|t| t.is_none()) && epub.toc.len() == page_count {
        for (index, page) in epub.pages.iter().enumerate() {
            if let Some(entry) = epub.toc.get(index) {
                if !entry.label.trim().is_empty() {
                    titles[page.index] = Some(entry.label.trim().to_string());
                }
            }
        }
    }

    // 方案 3：启发式标题。
    titles
        .into_iter()
        .enumerate()
        .map(|(index, title)| {
            title.unwrap_or_else(|| heuristic_title(&epub.pages[index].content, index))
        })
        .collect()
}

fn heuristic_title(content: &str, index: usize) -> String {
    let first = content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    let chars = first.chars().count();
    if chars > 0 && chars <= 60 {
        first.to_string()
    } else {
        format!("第 {} 章", index + 1)
    }
}

fn write_cover(
    epub: &Epub,
    structure: Option<&EpubStructure>,
    paths: &AppPaths,
    book_id: &str,
) -> AppResult<Option<String>> {
    if epub.images.is_empty() {
        return Ok(None);
    }
    let target = structure.and_then(|s| s.cover_href.as_deref());
    let image = target
        .and_then(|href| {
            epub.images
                .iter()
                .find(|image| image_matches(href, &image.href))
        })
        .or_else(|| {
            epub.images
                .iter()
                .find(|image| !image.content.is_empty() && image.media_type.starts_with("image/"))
        });
    let Some(image) = image else {
        return Ok(None);
    };
    if image.content.is_empty() {
        return Ok(None);
    }
    let ext = cover_ext(&image.media_type, &image.href);
    let file_name = format!("{book_id}.{ext}");
    let full_path = paths.covers_dir().join(&file_name);
    std::fs::write(&full_path, &image.content)
        .map_err(|e| AppError::new("IO", format!("保存封面失败：{e}")))?;
    Ok(Some(full_path.to_string_lossy().to_string()))
}

fn image_matches(target: &str, candidate: &str) -> bool {
    let target = target.replace('\\', "/");
    let candidate = candidate.replace('\\', "/");
    if target == candidate {
        return true;
    }
    if target.ends_with(&candidate) || candidate.ends_with(&target) {
        return true;
    }
    let target_name = target.rsplit('/').next().unwrap_or(&target);
    let candidate_name = candidate.rsplit('/').next().unwrap_or(&candidate);
    !target_name.is_empty() && target_name == candidate_name
}

fn cover_ext(media_type: &str, href: &str) -> String {
    match media_type.to_ascii_lowercase().as_str() {
        "image/jpeg" | "image/jpg" => return "jpg".to_string(),
        "image/png" => return "png".to_string(),
        "image/gif" => return "gif".to_string(),
        "image/webp" => return "webp".to_string(),
        _ => {}
    }
    href.rsplit('.')
        .next()
        .map(|ext| ext.to_ascii_lowercase())
        .filter(|ext| matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "gif" | "webp"))
        .unwrap_or_else(|| "img".to_string())
}
