//! Rust 核心集成测试：EPUB 导入、章节、进度、去重、TTS 配置解析。

use std::io::Write;
use std::path::{Path, PathBuf};

use reader_core::models::TtsConfigInput;
use reader_core::paths::AppPaths;
use reader_core::{db, epub_import, tts};

fn write_sample_epub(path: &Path) {
    let file = std::fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();

    zip.start_file("META-INF/container.xml", deflated).unwrap();
    zip.write_all(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#
            .as_bytes(),
    )
    .unwrap();

    zip.start_file("OEBPS/content.opf", deflated).unwrap();
    zip.write_all(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="bookid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>测试书</dc:title>
    <dc:creator>测试作者</dc:creator>
    <dc:language>zh-CN</dc:language>
    <dc:identifier id="bookid">urn:uuid:test-book-1</dc:identifier>
    <meta name="cover" content="cover-img"/>
  </metadata>
  <manifest>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/>
    <item id="c2" href="c2.xhtml" media-type="application/xhtml+xml"/>
    <item id="cover-img" href="cover.png" media-type="image/png"/>
  </manifest>
  <spine toc="ncx">
    <itemref idref="c1"/>
    <itemref idref="c2"/>
  </spine>
</package>"#
            .as_bytes(),
    )
    .unwrap();

    zip.start_file("OEBPS/toc.ncx", deflated).unwrap();
    zip.write_all(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <navMap>
    <navPoint id="n1"><navLabel><text>第一章 开始</text></navLabel><content src="c1.xhtml"/></navPoint>
    <navPoint id="n2"><navLabel><text>第二段</text></navLabel><content src="c1.xhtml#sec2"/></navPoint>
    <navPoint id="n3"><navLabel><text>第二章 继续</text></navLabel><content src="c2.xhtml"/></navPoint>
  </navMap>
</ncx>"#
            .as_bytes(),
    )
    .unwrap();

    zip.start_file("OEBPS/c1.xhtml", deflated).unwrap();
    zip.write_all(
        "<html><body><h1>第一章 开始</h1><p id=\"sec1\">这是第一章的第一段。</p><p id=\"sec2\">这是第二段，包含中文标点。</p></body></html>"
            .as_bytes(),
    )
    .unwrap();

    zip.start_file("OEBPS/c2.xhtml", deflated).unwrap();
    zip.write_all("<html><body><h1>第二章 继续</h1><p>第二章正文。</p></body></html>".as_bytes())
        .unwrap();

    // 1x1 PNG
    let png: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x60,
        0x00, 0x00, 0x00, 0x02, 0x00, 0x01, 0xE2, 0x21, 0xBC, 0x33, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    zip.start_file("OEBPS/cover.png", deflated).unwrap();
    zip.write_all(png).unwrap();
    zip.finish().unwrap();
}

fn temp_paths() -> (tempfile::TempDir, AppPaths) {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::new(dir.path().join("data"));
    paths.ensure_dirs().unwrap();
    (dir, paths)
}

#[test]
fn import_chapter_progress_delete_roundtrip() {
    let (dir, paths) = temp_paths();
    let epub_path: PathBuf = dir.path().join("book.epub");
    write_sample_epub(&epub_path);

    let mut conn = db::open(&paths).unwrap();
    let book = epub_import::import_book(&mut conn, &paths, &epub_path).unwrap();
    assert_eq!(book.title, "测试书");
    assert_eq!(book.author.as_deref(), Some("测试作者"));
    assert_eq!(book.chapter_count, 2);
    assert!(book
        .cover_path
        .as_ref()
        .map(|p| Path::new(p).is_file())
        .unwrap_or(false));

    let detail = db::get_book_detail(&conn, &book.id).unwrap();
    assert_eq!(detail.chapters.len(), 2);
    assert_eq!(detail.chapters[0].title, "第一章 开始");
    assert_eq!(detail.chapters[1].title, "第二章 继续");

    let chapter = db::get_chapter(&conn, &book.id, 0).unwrap();
    assert_eq!(chapter.title, "第一章 开始");
    assert!(chapter
        .paragraphs
        .iter()
        .any(|p| p.contains("这是第一章的第一段")));
    assert!(chapter.char_count > 0);

    db::save_progress(&conn, &book.id, 1, 42).unwrap();
    let progress = db::load_progress(&conn, &book.id).unwrap();
    assert_eq!(progress.chapter_index, 1);
    assert_eq!(progress.char_offset, 42);

    // 章节越界自动夹取
    db::save_progress(&conn, &book.id, 99, -5).unwrap();
    let progress = db::load_progress(&conn, &book.id).unwrap();
    assert_eq!(progress.chapter_index, 1);
    assert_eq!(progress.char_offset, 0);

    // 重复导入应返回同一本书
    let again = epub_import::import_book(&mut conn, &paths, &epub_path).unwrap();
    assert_eq!(again.id, book.id);
    assert_eq!(db::list_books(&conn).unwrap().len(), 1);

    db::delete_book(&conn, &book.id, &paths).unwrap();
    assert!(db::list_books(&conn).unwrap().is_empty());
}

#[test]
fn toc_anchors_bookmarks_and_reader_settings() {
    let (dir, paths) = temp_paths();
    let epub_path: PathBuf = dir.path().join("book.epub");
    write_sample_epub(&epub_path);

    let mut conn = db::open(&paths).unwrap();
    let book = epub_import::import_book(&mut conn, &paths, &epub_path).unwrap();

    // 目录：章节条目 + 锚点条目（示例书 NCX 锚点指向“这是第二段”所在段落）。
    let toc = db::list_toc(&conn, &book.id).unwrap();
    assert!(toc.iter().any(|item| !item.is_anchor && item.label == "第一章 开始"));
    let anchor = toc
        .iter()
        .find(|item| item.is_anchor && item.label == "第二段");
    let anchor = anchor.expect("应解析出章节内锚点");
    assert_eq!(anchor.chapter_index, 0);
    let chapter = db::get_chapter(&conn, &book.id, 0).unwrap();
    let joined = chapter.paragraphs.join("\n\n");
    let matched: String = joined
        .chars()
        .skip(anchor.char_offset as usize)
        .take(4)
        .collect();
    assert!(matched.starts_with("这是第二"), "锚点偏移应指向该段落：{matched}");

    // 书签：新增、重复位置更新备注、列表、删除。
    let input = reader_core::models::BookmarkInput {
        book_id: book.id.clone(),
        chapter_index: 1,
        char_offset: 7,
        note: Some("这里是重点".to_string()),
    };
    let first = db::add_bookmark(&conn, &input).unwrap();
    assert_eq!(first.chapter_index, 1);
    assert_eq!(first.char_offset, 7);
    assert_eq!(first.chapter_title, "第二章 继续");
    let again = db::add_bookmark(&conn, &input).unwrap();
    assert_eq!(again.id, first.id, "同一位置不应产生重复书签");
    let list = db::list_bookmarks(&conn, &book.id).unwrap();
    assert_eq!(list.len(), 1);
    db::delete_bookmark(&conn, list[0].id).unwrap();
    assert!(db::list_bookmarks(&conn, &book.id).unwrap().is_empty());

    // 排版设置：默认值、越界夹取、持久化。
    let defaults = db::get_reader_settings(&conn).unwrap();
    assert_eq!(defaults.theme, "dark");
    assert!(defaults.font_size >= 14.0);
    let saved = db::set_reader_settings(
        &conn,
        r#"{"fontFamily":"Microsoft YaHei UI","fontSize":40,"lineHeight":10,"margin":-5,"theme":"sepia","followTts":true,"wordTracking":true}"#,
    )
    .unwrap();
    assert_eq!(saved.font_size, 32.0);
    assert_eq!(saved.theme, "sepia");
    assert_eq!(saved.margin, 0.0);
    assert!(saved.line_height >= saved.font_size * 1.3);
    assert!(saved.follow_tts);
    assert!(saved.word_tracking);
    let reloaded = db::get_reader_settings(&conn).unwrap();
    assert_eq!(reloaded.theme, "sepia");
}

#[test]
fn search_book_uses_reader_offset_coordinates() {
    let (dir, paths) = temp_paths();
    let epub_path: PathBuf = dir.path().join("book.epub");
    write_sample_epub(&epub_path);

    let mut conn = db::open(&paths).unwrap();
    let book = epub_import::import_book(&mut conn, &paths, &epub_path).unwrap();

    let results = db::search_book(&conn, &book.id, "第二段", 10).unwrap();
    assert_eq!(results.len(), 1, "应命中一次：{results:?}");
    let hit = &results[0];
    assert_eq!(hit.chapter_index, 0);
    assert_eq!(hit.chapter_title, "第一章 开始");
    assert_eq!(hit.match_length, 3);

    // 偏移必须与阅读页一致：段落之间用两个换行连接。
    let chapter = db::get_chapter(&conn, &book.id, 0).unwrap();
    let joined = chapter.paragraphs.join("\n\n");
    let expected = joined.find("第二段").unwrap();
    let expected_chars = joined[..expected].chars().count() as i32;
    assert_eq!(hit.char_offset, expected_chars);
    let start = hit.char_offset as usize;
    let matched: String = joined.chars().skip(start).take(3).collect();
    assert_eq!(matched, "第二段");
    assert!(hit.snippet.contains("第二段"));

    // 大小写不敏感 + 无结果
    let none = db::search_book(&conn, &book.id, "不存在的关键词", 10).unwrap();
    assert!(none.is_empty());

    // limit 生效
    let many = db::search_book(&conn, &book.id, "第一章", 1).unwrap();
    assert!(many.len() <= 1);

    // 空查询返回空
    assert!(db::search_book(&conn, &book.id, "   ", 10).unwrap().is_empty());
}

#[test]
fn api_keys_are_stored_encrypted_with_dpapi() {
    let (_dir, paths) = temp_paths();
    let conn = db::open(&paths).unwrap();

    let input = TtsConfigInput {
        provider: Some("mimo".to_string()),
        mimo_api_key: Some("sk-plaintext-mimo-123".to_string()),
        role_api_key: Some("sk-plaintext-role-456".to_string()),
        ..Default::default()
    };
    tts::set_config(&conn, &paths, &serde_json::to_string(&input).unwrap()).unwrap();

    // 落库内容不得出现明文，必须是 DPAPI 密文。
    let raw = db::get_setting(&conn, tts::SETTINGS_KEY).unwrap().unwrap();
    assert!(!raw.contains("sk-plaintext-mimo-123"), "MiMo Key 不能明文入库：{raw}");
    assert!(!raw.contains("sk-plaintext-role-456"), "角色 API Key 不能明文入库：{raw}");
    assert!(raw.contains("dpapi:v1:"), "应写入 DPAPI 密文：{raw}");

    // 密文可解密回原文（同一 Windows 用户）。
    let stored: TtsConfigInput = serde_json::from_str(&raw).unwrap();
    assert_eq!(
        reader_core::secret::reveal(stored.mimo_api_key.as_deref().unwrap()).as_deref(),
        Some("sk-plaintext-mimo-123")
    );
    assert_eq!(
        reader_core::secret::reveal(stored.role_api_key.as_deref().unwrap()).as_deref(),
        Some("sk-plaintext-role-456")
    );

    // resolve_config 内部拿到的仍是明文，可用于请求。
    let resolved = tts::resolve_config(&conn, &paths);
    assert!(resolved.mimo_api_key_set);
    if std::env::var("MIMO_API_KEY").is_err() {
        assert_eq!(resolved.mimo_api_key.as_deref(), Some("sk-plaintext-mimo-123"));
    }

    // 清空 Key 时删除记录。
    let clear = TtsConfigInput {
        mimo_api_key: Some(String::new()),
        role_api_key: Some(String::new()),
        ..Default::default()
    };
    tts::set_config(&conn, &paths, &serde_json::to_string(&clear).unwrap()).unwrap();
    let raw = db::get_setting(&conn, tts::SETTINGS_KEY).unwrap().unwrap();
    assert!(!raw.contains("dpapi:v1:"));
}

#[test]
fn legacy_plaintext_keys_are_migrated_on_startup() {
    let (_dir, paths) = temp_paths();
    let conn = db::open(&paths).unwrap();

    // 模拟旧版本写入的明文配置。
    let legacy = r#"{"provider":"mimo","mimoApiKey":"sk-legacy-plain-789","roleApiKey":"sk-legacy-role-000"}"#;
    db::set_setting(&conn, tts::SETTINGS_KEY, legacy).unwrap();

    let migrated = tts::migrate_secrets(&conn).unwrap();
    assert!(migrated, "首次迁移应发生");
    let raw = db::get_setting(&conn, tts::SETTINGS_KEY).unwrap().unwrap();
    assert!(!raw.contains("sk-legacy-plain-789"));
    assert!(!raw.contains("sk-legacy-role-000"));
    assert!(raw.contains("dpapi:v1:"));

    // 幂等：再次迁移不再改动。
    assert!(!tts::migrate_secrets(&conn).unwrap());

    // 迁移后仍能正常解析出可用 Key。
    let resolved = tts::resolve_config(&conn, &paths);
    assert!(resolved.mimo_api_key_set);
    assert!(resolved.role_api_key_set);
}

#[test]
fn tts_config_resolution_and_voice_scan() {
    let (_dir, paths) = temp_paths();
    let conn = db::open(&paths).unwrap();

    let piper_dir = paths.piper_dir();
    std::fs::create_dir_all(piper_dir.join("espeak-ng-data")).unwrap();
    std::fs::write(piper_dir.join("piper.exe"), b"fake").unwrap();
    let voices_dir = paths.voices_dir();
    std::fs::write(voices_dir.join("demo.onnx"), b"fake").unwrap();
    std::fs::write(
        voices_dir.join("demo.onnx.json"),
        r#"{"audio":{"quality":"medium"},"language":{"name_native":"测试语言"},"dataset":"demo"}"#,
    )
    .unwrap();

    let input = TtsConfigInput {
        provider: Some("piper".to_string()),
        ..Default::default()
    };
    db::set_setting(
        &conn,
        tts::SETTINGS_KEY,
        &serde_json::to_string(&input).unwrap(),
    )
    .unwrap();

    let config = tts::resolve_config(&conn, &paths);
    assert!(
        config.configured,
        "Piper 配置文件齐全时应当可用：{config:?}"
    );
    assert_eq!(config.provider, "piper");
    assert_eq!(config.default_voice_id.as_deref(), Some("demo"));

    let voices = tts::list_voices(&conn, &paths);
    assert_eq!(voices.len(), 1);
    assert_eq!(voices[0].id, "demo");
    assert!(voices[0].display_name.contains("测试语言"));
    assert_eq!(voices[0].quality.as_deref(), Some("medium"));
}

#[test]
fn mimo_config_and_preset_voices() {
    let (_dir, paths) = temp_paths();
    let conn = db::open(&paths).unwrap();

    let input = TtsConfigInput {
        provider: Some("mimo".to_string()),
        mimo_api_key: Some("test-key-not-real".to_string()),
        mimo_base_url: Some("https://api.xiaomimimo.com/v1".to_string()),
        mimo_model: Some("mimo-v2.5-tts".to_string()),
        mimo_voice: Some("冰糖".to_string()),
        ..Default::default()
    };
    db::set_setting(
        &conn,
        tts::SETTINGS_KEY,
        &serde_json::to_string(&input).unwrap(),
    )
    .unwrap();

    let config = tts::resolve_config(&conn, &paths);
    assert_eq!(config.provider, "mimo");
    assert!(config.configured, "MiMo 配置应可用：{config:?}");
    assert!(config.mimo_api_key_set);
    assert_eq!(config.default_voice_id.as_deref(), Some("冰糖"));

    // API Key 绝不能出现在返回给前端的 JSON 中。
    let json = serde_json::to_string(&config).unwrap();
    assert!(!json.contains("test-key-not-real"));
    assert!(!json.contains("mimoApiKey\""));

    let voices = tts::list_voices(&conn, &paths);
    assert_eq!(voices.len(), 8);
    assert!(voices.iter().any(|v| v.id == "冰糖"));
    assert!(voices.iter().any(|v| v.id == "Chloe"));
}
