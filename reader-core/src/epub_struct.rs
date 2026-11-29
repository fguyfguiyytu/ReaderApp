//! 轻量 OPF/NCX 结构解析。
//!
//! `epub-parser` 提供元数据与纯文本正文，但不暴露 spine 的 href，因此这里直接读取
//! EPUB 压缩包中的 `container.xml`、OPF 与 NCX（或 EPUB3 nav），用于把目录项精确映射到
//! 正文页序号，并定位封面图片。解析失败返回 `None`，上层自动退回启发式标题。

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::Reader;
use zip::ZipArchive;

#[derive(Clone, Debug, Default)]
pub struct TocEntry {
    /// 展示文字
    pub label: String,
    /// 原始 href（可能带 #锚点）
    pub href: String,
    /// 解析后的 zip 内路径（不带锚点）
    pub zip_href: String,
}

#[derive(Clone, Debug, Default)]
pub struct EpubStructure {
    /// spine 顺序的 zip 内路径
    pub spine_hrefs: Vec<String>,
    /// 目录项（NCX 或 nav）
    pub toc: Vec<TocEntry>,
    /// 封面图片的 zip 内路径
    pub cover_href: Option<String>,
}

impl EpubStructure {
    /// 把目录 href 映射为 spine 序号。
    pub fn spine_index(&self, zip_href: &str) -> Option<usize> {
        if zip_href.is_empty() {
            return None;
        }
        self.spine_hrefs.iter().position(|h| h == zip_href)
    }
}

#[derive(Clone, Debug)]
struct ManifestItem {
    href: String,
    media_type: String,
}

#[derive(Default)]
struct OpfParsed {
    manifest: HashMap<String, ManifestItem>,
    spine_idrefs: Vec<String>,
    toc_id: Option<String>,
    cover_id: Option<String>,
    nav_href: Option<String>,
    ncx_href: Option<String>,
}

/// 解析 EPUB 结构；任何一步失败返回 None。
pub fn parse(path: &Path) -> Option<EpubStructure> {
    let file = std::fs::File::open(path).ok()?;
    let mut zip = ZipArchive::new(file).ok()?;

    let container = read_entry(&mut zip, "META-INF/container.xml")?;
    let opf_path = parse_container(&container)?;
    let opf_xml = read_entry(&mut zip, &opf_path)?;
    let opf_dir = dir_of(&opf_path);
    let opf = parse_opf(&opf_xml);

    let mut spine_hrefs = Vec::new();
    for idref in &opf.spine_idrefs {
        if let Some(item) = opf.manifest.get(idref) {
            let href = resolve(&opf_dir, &item.href);
            if !href.is_empty() {
                spine_hrefs.push(href);
            }
        }
    }

    let cover_href = opf
        .cover_id
        .as_ref()
        .and_then(|id| opf.manifest.get(id))
        .map(|item| resolve(&opf_dir, &item.href))
        .filter(|s| !s.is_empty());

    // 优先 NCX，其次 EPUB3 nav。
    let mut toc = Vec::new();
    let ncx_href = opf.ncx_href.clone().or_else(|| {
        opf.manifest
            .values()
            .find(|item| item.media_type == "application/x-dtbncx+xml")
            .map(|item| item.href.clone())
    });
    if let Some(ncx_href) = ncx_href {
        let ncx_path = resolve(&opf_dir, &ncx_href);
        if let Some(xml) = read_entry(&mut zip, &ncx_path) {
            toc = parse_ncx(&xml);
        }
    }
    if toc.is_empty() {
        if let Some(nav_href) = &opf.nav_href {
            let nav_path = resolve(&opf_dir, nav_href);
            if let Some(xml) = read_entry(&mut zip, &nav_path) {
                toc = parse_nav(&xml);
            }
        }
    }
    for entry in &mut toc {
        entry.zip_href = resolve(&opf_dir, &entry.href);
    }

    Some(EpubStructure {
        spine_hrefs,
        toc,
        cover_href,
    })
}

fn read_entry(zip: &mut ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    let mut file = zip.by_name(name).ok()?;
    let mut buf = String::new();
    file.read_to_string(&mut buf).ok()?;
    Some(buf)
}

fn local_name(e: &BytesStart) -> String {
    String::from_utf8_lossy(e.name().local_name().as_ref()).to_string()
}

fn local_name_end(e: &BytesEnd) -> String {
    String::from_utf8_lossy(e.name().as_ref()).to_string()
}

fn attr(e: &BytesStart, key: &[u8]) -> Option<String> {
    for attribute in e.attributes().with_checks(false).flatten() {
        if attribute.key.local_name().as_ref() == key {
            if let Ok(value) = attribute.unescape_value() {
                return Some(value.into_owned());
            }
        }
    }
    None
}

fn parse_container(xml: &str) -> Option<String> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                if local_name(&e) == "rootfile" {
                    if let Some(path) = attr(&e, b"full-path") {
                        if !path.trim().is_empty() {
                            return Some(path);
                        }
                    }
                }
            }
            Ok(Event::Eof) => return None,
            Err(_) => return None,
            _ => {}
        }
        buf.clear();
    }
}

fn parse_opf(xml: &str) -> OpfParsed {
    let mut out = OpfParsed::default();
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let name = local_name(&e);
                match name.as_str() {
                    "item" => {
                        let id = attr(&e, b"id");
                        let href = attr(&e, b"href");
                        if let (Some(id), Some(href)) = (id, href) {
                            let media_type = attr(&e, b"media-type").unwrap_or_default();
                            let properties = attr(&e, b"properties").unwrap_or_default();
                            if properties.split_whitespace().any(|p| p == "nav") {
                                out.nav_href = Some(href.clone());
                            }
                            out.manifest.insert(id, ManifestItem { href, media_type });
                        }
                    }
                    "itemref" => {
                        if let Some(idref) = attr(&e, b"idref") {
                            out.spine_idrefs.push(idref);
                        }
                    }
                    "spine" => {
                        if let Some(toc) = attr(&e, b"toc") {
                            out.toc_id = Some(toc);
                        }
                    }
                    "meta" => {
                        if attr(&e, b"name").as_deref() == Some("cover") {
                            if let Some(content) = attr(&e, b"content") {
                                out.cover_id = Some(content);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    if let Some(toc_id) = &out.toc_id {
        out.ncx_href = out.manifest.get(toc_id).map(|item| item.href.clone());
    }
    out
}

fn parse_ncx(xml: &str) -> Vec<TocEntry> {
    let mut entries = Vec::new();
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut in_text = false;
    let mut text_buf = String::new();
    let mut pending_label: Option<String> = None;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = local_name(&e);
                match name.as_str() {
                    "text" => {
                        in_text = true;
                        text_buf.clear();
                    }
                    "content" => {
                        if let Some(src) = attr(&e, b"src") {
                            entries.push(TocEntry {
                                label: pending_label.take().unwrap_or_default(),
                                href: src,
                                zip_href: String::new(),
                            });
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                if local_name(&e) == "content" {
                    if let Some(src) = attr(&e, b"src") {
                        entries.push(TocEntry {
                            label: pending_label.take().unwrap_or_default(),
                            href: src,
                            zip_href: String::new(),
                        });
                    }
                }
            }
            Ok(Event::Text(e)) => {
                if in_text {
                    if let Ok(text) = e.unescape() {
                        text_buf.push_str(text.trim());
                    }
                }
            }
            Ok(Event::End(e)) => {
                if local_name_end(&e) == "text" {
                    in_text = false;
                    pending_label = Some(text_buf.trim().to_string());
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    entries
}

/// EPUB3 nav.xhtml：收集所有 `<a href>` 链接（顺序即目录顺序）。
fn parse_nav(xml: &str) -> Vec<TocEntry> {
    let mut entries = Vec::new();
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut in_anchor = false;
    let mut href: Option<String> = None;
    let mut text_buf = String::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                if local_name(&e) == "a" {
                    in_anchor = true;
                    href = attr(&e, b"href");
                    text_buf.clear();
                }
            }
            Ok(Event::Text(e)) => {
                if in_anchor {
                    if let Ok(text) = e.unescape() {
                        text_buf.push_str(text.trim());
                    }
                }
            }
            Ok(Event::End(e)) => {
                if local_name_end(&e) == "a" {
                    if let Some(href) = href.take() {
                        if !href.trim().is_empty() {
                            entries.push(TocEntry {
                                label: text_buf.trim().to_string(),
                                href,
                                zip_href: String::new(),
                            });
                        }
                    }
                    in_anchor = false;
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    entries
}

fn dir_of(path: &str) -> String {
    match path.rfind('/') {
        Some(idx) => path[..=idx].to_string(),
        None => String::new(),
    }
}

/// 把 OPF 内的相对 href 解析成 zip 内路径（去掉 #锚点、解码 %XX、处理 . 与 ..）。
pub fn resolve(base_dir: &str, href: &str) -> String {
    let href = href.split('#').next().unwrap_or(href);
    let href = href.split('?').next().unwrap_or(href);
    let decoded = percent_decode(href);
    let combined = if let Some(stripped) = decoded.strip_prefix('/') {
        stripped.to_string()
    } else if base_dir.is_empty() {
        decoded
    } else {
        format!("{base_dir}{decoded}")
    };
    normalize_path(&combined)
}

fn normalize_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex_value(bytes[i + 1]), hex_value(bytes[i + 2])) {
                out.push(high * 16 + low);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
