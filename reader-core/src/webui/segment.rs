//! 文本切分、引号对话标记与朗读分块。
//!
//! 本模块逐行等价移植自桌面版：
//! - `ReaderApp/Services/TextChunker.cs` 的 `SplitSegments` / `HasSpeakableContent`；
//! - `ReaderApp/Views/ReaderPage.xaml.cs` 的 `ComputeQuoteFlags` / `FindQuoteSpans` / `IsDialogueSpan`；
//! - `ReaderApp/Services/TtsService.cs` 的 `BuildChunks`。
//!
//! # 偏移单位（重要）
//!
//! C# 的 `string` 与浏览器 JS 的 `string` 都以 **UTF-16 code unit** 计数
//! （`string.Length` / `str.length`，一个代理对算 2 个单元）。为了让服务端返回的
//! `start` / `length` 能被前端直接用于 `text.substring(start, start + length)` 或
//! `Array.from` 之外的高亮切片，本模块所有偏移与长度一律使用 UTF-16 code unit，
//! 即等价于 `text.encode_utf16().count()`，而 **不是** Unicode 标量（Rust `char`）个数。
//!
//! 注意：Rust 的 `String` 本身按 UTF-8 字节索引，不能直接用 `&text[start..]`；
//! 需要按 UTF-16 偏移切片时请使用本模块的 [`substring_from`]。

/// 一个句子片段。
///
/// `start` / `length` 是整章文本（段落用 `\n\n` 连接）的 UTF-16 code unit 区间。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextSegment {
    pub start: usize,
    pub length: usize,
    pub text: String,
}

/// 一个朗读块：同音色的相邻片段合并，供一次 TTS 请求使用。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    pub text: String,
    pub voice: String,
    /// 块内文本长度（UTF-16 code unit，与 `text.encode_utf16().count()` 一致）。
    pub total_chars: usize,
    /// 块内每个片段的 `(start, length)`（整章文本的 UTF-16 偏移）。
    pub segments: Vec<(usize, usize)>,
}

/// 文本的 UTF-16 code unit 长度（与 C# `string.Length`、JS `str.length` 一致）。
pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// 按 UTF-16 偏移取 `text[start..]`；越界返回空串。
///
/// 用于 `startOffset` 续读：与桌面版/JS 的 `substring(startOffset)` 行为一致
/// （若偏移恰好落在代理对中间，会产生替换字符，与 JS 行为相同）。
pub fn substring_from(text: &str, start: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    if start >= units.len() {
        return String::new();
    }
    String::from_utf16_lossy(&units[start..])
}

/// 断句字符（与 C# `SplitSegments` 中的字符集合完全一致）。
fn is_segment_break(unit: u16) -> bool {
    matches!(
        unit,
        0x3002 // 。 ideographic full stop
            | 0xFF01 // ！ fullwidth exclamation
            | 0xFF1F // ？ fullwidth question
            | 0xFF1B // ； fullwidth semicolon
            | 0x2026 // … horizontal ellipsis
            | 0x0021 // !
            | 0x003F // ?
            | 0x003B // ;
            | 0x000A // \n
            | 0x201D // ”
            | 0x300D // 」
            | 0x300F // 』
    )
}

/// C# `char.IsHighSurrogate`：UTF-16 高位代理。
fn is_high_surrogate(unit: u16) -> bool {
    (0xD800..=0xDBFF).contains(&unit)
}

/// 与 C# `char.IsLetterOrDigit` 等价的近似实现：字母或数字。
///
/// Rust 的 `char::is_alphanumeric()` 覆盖 Unicode 字母与数字（含 `Nd`/`Nl`/`No`），
/// 对中日韩文字与拉丁字母、数字的判断与 C# 一致；仅极少数数字类别的边界行为可能不同。
fn has_speakable_content(text: &str) -> bool {
    text.chars().any(|ch| ch.is_alphanumeric())
}

/// 把整章文本切成句子片段（`TextChunker.SplitSegments` 的逐行等价移植）。
///
/// 规则：在 `。！？；…!?;\n”」』` 处断句；单段不超过 `max_length` 个 UTF-16 单元；
/// 跳过纯空白/纯标点片段；不会把 UTF-16 代理对切成两半。
pub fn split_segments(text: &str, max_length: usize) -> Vec<TextSegment> {
    let max_length = max_length.max(1);
    let units: Vec<u16> = text.encode_utf16().collect();
    let total = units.len();
    let mut segments: Vec<TextSegment> = Vec::new();
    let mut start = 0usize;
    while start < total {
        let mut end = start;
        while end < total {
            let unit = units[end];
            end += 1;
            if end - start >= max_length {
                break;
            }
            if is_segment_break(unit) {
                break;
            }
        }
        // 不要把 UTF-16 代理对切成两半。
        if end < total && end > start && is_high_surrogate(units[end - 1]) {
            end -= 1;
        }
        if end <= start {
            end = start + 1;
        }
        let piece = String::from_utf16_lossy(&units[start..end]);
        if !piece.trim().is_empty() && has_speakable_content(&piece) {
            segments.push(TextSegment {
                start,
                length: end - start,
                text: piece,
            });
        }
        start = end;
    }
    segments
}

/// 找出所有成对的引号区间 `(start, end)`（引号字符本身的下标）。
///
/// 移植自 `FindQuoteSpans`：`“「『` 入栈，`”」』` 出栈配对；ASCII `"` 按栈顶类型
/// 决定开/闭。
///
/// 准确率改进（旁白识别）：
/// - **按段落结算**：遇到换行时，把该段落里仍未闭合的开引号视为“到段尾闭合”；
///   这样某段漏写闭引号（OCR/排版问题）不会把后面整章旁白都吞进对话区间；
/// - 只开不闭、且后面没有任何内容的引号整段丢弃（避免孤立的 “ 造成误判）。
fn find_quote_spans(units: &[u16]) -> Vec<(usize, usize)> {
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut stack: Vec<(usize, u16)> = Vec::new();

    fn close_paragraph(stack: &mut Vec<(usize, u16)>, until: usize, spans: &mut Vec<(usize, usize)>) {
        while let Some((open, _)) = stack.pop() {
            // 把段落边界当作“闭合引号”：content 为 units[open+1..until]。
            if until > open + 1 {
                spans.push((open, until));
            }
        }
    }

    for (index, &unit) in units.iter().enumerate() {
        match unit {
            0x000A | 0x000D => {
                // 段落边界：未闭合的引号按段尾闭合，避免跨段吞掉旁白。
                close_paragraph(&mut stack, index, &mut spans);
            }
            0x201C | 0x300C | 0x300E => stack.push((index, unit)), // “ 「 『
            0x201D | 0x300D | 0x300F => {
                // ” 」 』
                if let Some((open, _)) = stack.pop() {
                    if index > open + 1 {
                        spans.push((open, index));
                    }
                }
            }
            0x0022 => {
                // ASCII 双引号："，需要看栈顶决定是开还是闭。
                if matches!(stack.last(), Some((_, 0x0022))) {
                    if let Some((open, _)) = stack.pop() {
                        if index > open + 1 {
                            spans.push((open, index));
                        }
                    }
                } else {
                    stack.push((index, unit));
                }
            }
            _ => {}
        }
    }
    // 全文最后一段同样结算，不把未闭合引号拖到文本末尾。
    close_paragraph(&mut stack, units.len(), &mut spans);
    spans
}

/// 判断一个引号区间是不是“对话引号”，而不是行文中的引用词/术语/书名。
///
/// 准确率改进：不再“内容够长就判为对话”。只有满足以下任一条件才算对话：
/// - 引号内含句末标点（对话通常有 。！？…）；
/// - 引号后紧跟“说/道/问/喊/声音”等提示语；
/// - 引号前是冒号（`他说：“……”`）；
/// - 引号独占段落开头且以句末标点结尾（网文常见的整段对白）。
///
/// 这样 `所谓“内卷式竞争”，就是……`、`“World Health Organization”` 这类
/// 行文里的引用不会被误判成角色对白，旁白识别更准。
fn is_dialogue_span(units: &[u16], start: usize, end: usize) -> bool {
    let content_start = start + 1;
    let content_length = end.saturating_sub(content_start);
    if content_length == 0 {
        return false;
    }
    let content =
        String::from_utf16_lossy(&units[content_start..content_start + content_length]);

    let before_start = start.saturating_sub(40);
    let before = String::from_utf16_lossy(&units[before_start..start]);
    let before = before.trim_end();

    let after_length = 48.min(units.len().saturating_sub(end + 1));
    let after = if after_length > 0 {
        String::from_utf16_lossy(&units[end + 1..end + 1 + after_length])
    } else {
        String::new()
    };

    let contains_sentence_punctuation = content
        .chars()
        .any(|ch| matches!(ch, '。' | '！' | '？' | '；' | '…'));
    let trimmed = content.trim_end_matches(['”', '」', '』', ' ', '\u{3000}']);
    let ends_with_terminal = trimmed
        .chars()
        .last()
        .is_some_and(|ch| matches!(ch, '。' | '！' | '？' | '…' | '；' | '!' | '?' | ';'));
    let attributed_after = [
        "说", "道", "问", "喊", "叫", "答", "声音", "开口", "回答", "低语", "咕哝",
    ]
    .iter()
    .any(|hint| after.contains(hint));
    let colon_before = before.ends_with('：') || before.ends_with(':');
    let at_paragraph_start = before.is_empty()
        || before.ends_with('\n')
        || before.ends_with('\r')
        || before.chars().last().is_some_and(|ch| ch == '\u{3000}');

    let dialogue = contains_sentence_punctuation
        || attributed_after
        || colon_before
        || (at_paragraph_start && ends_with_terminal);
    dialogue
}

/// 计算每个片段是否处于“对话引号”内（`ComputeQuoteFlags` 的等价移植）。
///
/// 注意：`text` 必须是整章完整文本，`segments` 的偏移是相对整章文本的
/// UTF-16 code unit 偏移（`startOffset` 续读时已把偏移加回）。
///
/// 准确率改进：不再“碰到引号就算对话”，而是按**片段内对话字数占比 ≥ 50%**
/// 判定。这样 `他念了一句“阿弥陀佛”就转身走了。` 这类旁白为主、只带一段
/// 短引用的句子仍然算旁白，不会莫名其妙换角色音色。
pub fn compute_quote_flags(text: &str, segments: &[TextSegment]) -> Vec<bool> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let dialogue_spans: Vec<(usize, usize)> = find_quote_spans(&units)
        .into_iter()
        .filter(|(start, end)| is_dialogue_span(&units, *start, *end))
        .collect();
    segments
        .iter()
        .map(|segment| {
            let segment_start = segment.start;
            let segment_end = segment.start + segment.length;
            if segment.length == 0 {
                return false;
            }
            let mut covered = 0usize;
            for (start, end) in &dialogue_spans {
                let overlap_start = segment_start.max(*start);
                let overlap_end = segment_end.min(end + 1);
                if overlap_end > overlap_start {
                    covered += overlap_end - overlap_start;
                }
            }
            // 有一半以上的字符落在对话引号内才算对话；否则保持旁白。
            covered * 2 >= segment.length
        })
        .collect()
}

/// 把句子按“同一音色 + 字数上限”合并成合成块（`BuildChunks` 的等价移植）。
///
/// - `chunk_chars`：单块文本上限（UTF-16 单元数，桌面版 `MaxChunkChars = 180`）；
/// - `chunk_segments`：单块最多片段数（桌面版 `MaxChunkSegments = 4`）。
pub fn build_chunks(
    segments: &[TextSegment],
    voices: &[String],
    chunk_chars: usize,
    chunk_segments: usize,
) -> Vec<Chunk> {
    let chunk_chars = chunk_chars.max(1);
    let chunk_segments = chunk_segments.max(1);
    let mut chunks: Vec<Chunk> = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        let voice = voices
            .get(index)
            .map(String::as_str)
            .filter(|voice| !voice.trim().is_empty())
            .unwrap_or_default()
            .to_string();
        if let Some(last) = chunks.last_mut() {
            if last.voice == voice
                && last.segments.len() < chunk_segments
                && last.total_chars + segment.length <= chunk_chars
            {
                last.text.push_str(&segment.text);
                last.total_chars += segment.length;
                last.segments.push((segment.start, segment.length));
                continue;
            }
        }
        chunks.push(Chunk {
            text: segment.text.clone(),
            voice,
            total_chars: segment.length,
            segments: vec![(segment.start, segment.length)],
        });
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::{build_chunks, compute_quote_flags, split_segments, substring_from, utf16_len};

    #[test]
    fn utf16_offsets_match_csharp_and_js() {
        assert_eq!(utf16_len("abc"), 3);
        // 中文 BMP 字符算 1 个 UTF-16 单元。
        assert_eq!(utf16_len("你好。"), 3);
        // 表情是代理对，算 2 个 UTF-16 单元（Rust char 只有 1 个）。
        assert_eq!(utf16_len("😀"), 2);
        assert_eq!(utf16_len("a😀b"), 4);
        assert_eq!(substring_from("a😀b", 1), "😀b");
        assert_eq!(substring_from("a😀b", 3), "b");
        // 偏移落在代理对中间时与 JS `substring` 一致：产生替换字符。
        assert!(substring_from("a😀b", 2).ends_with('b'));
        assert_eq!(substring_from("a😀b", 9), "");
    }

    #[test]
    fn split_segments_breaks_on_cjk_punctuation() {
        let segments = split_segments("第一句。第二句！第三句？", 160);
        let texts: Vec<&str> = segments.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["第一句。", "第二句！", "第三句？"]);
        // 偏移必须连续且可拼回原文。
        let mut rebuilt = String::new();
        let mut expected_start = 0;
        for segment in &segments {
            assert_eq!(segment.start, expected_start);
            assert_eq!(segment.length, utf16_len(&segment.text));
            rebuilt.push_str(&segment.text);
            expected_start += segment.length;
        }
        assert_eq!(rebuilt, "第一句。第二句！第三句？");
    }

    #[test]
    fn split_segments_skips_punctuation_only_and_respects_max_length() {
        let segments = split_segments("。。！\n\n有内容的句子。", 160);
        let texts: Vec<&str> = segments.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["有内容的句子。"]);

        // 超长无标点文本按 max_length 硬切（max_length 含在片段内）。
        let long = "一".repeat(25);
        let segments = split_segments(&long, 10);
        assert_eq!(segments.len(), 3);
        assert_eq!(segments[0].length, 10);
        assert_eq!(segments[1].start, 10);
        assert_eq!(segments[2].start, 20);
    }

    #[test]
    fn split_segments_never_splits_surrogate_pair() {
        // max_length=3 时边界正好落在代理对之后：不能把 😀 切成两半，也不能丢字符。
        let segments = split_segments("a😀b", 3);
        let texts: Vec<&str> = segments.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["a😀", "b"]);
        assert_eq!(segments[0].start, 0);
        assert_eq!(segments[0].length, 3);
        assert_eq!(segments[1].start, 3);
        assert_eq!(segments[1].length, 1);
    }

    #[test]
    fn quote_flags_match_desktop_example() {
        // 与 reader-core/src/tts.rs 测试里的场景一致：整段引号对话 + 引号后的旁白。
        let text = "“一箱打折的袋装奶！还有去传达室看看！还玩游戏？有什么用？”婶婶的声音响起。";
        let segments = split_segments(text, 160);
        let flags = compute_quote_flags(text, &segments);
        assert_eq!(segments.len(), 5);
        assert_eq!(flags, vec![true, true, true, true, false]);
    }

    #[test]
    fn quote_flags_ignore_inline_terms() {
        // “GG” 这类短引用词属于叙述，不应触发换声。
        let text = "他说“GG”是游戏术语。";
        let segments = split_segments(text, 160);
        let flags = compute_quote_flags(text, &segments);
        assert!(flags.iter().all(|flag| !flag));

        // 带“说/道”提示或句内标点的引号才算对话。
        let dialogue = "“走吧。”他说。";
        let segments = split_segments(dialogue, 160);
        let flags = compute_quote_flags(dialogue, &segments);
        assert_eq!(flags, vec![true, false]);
    }

    #[test]
    fn quote_flags_close_unclosed_quote_at_paragraph_end() {
        // 漏写闭引号时，只把当前段落当对话；下一段旁白不能被吞进去。
        let text = "“他走了。\n第二天早上，阳光照进房间。\n他起身穿好衣服。";
        let segments = split_segments(text, 160);
        let flags = compute_quote_flags(text, &segments);
        assert_eq!(flags, vec![true, false, false]);
    }

    #[test]
    fn quote_flags_long_reference_is_still_narration() {
        // 行文里引用机构/术语（哪怕很长、没有句内标点）仍然是旁白。
        let text = "报告引用“世界卫生组织关于病毒传播的长期研究结论”作为依据。";
        let segments = split_segments(text, 160);
        let flags = compute_quote_flags(text, &segments);
        assert!(flags.iter().all(|flag| !flag), "flags={flags:?}");
    }

    #[test]
    fn quote_flags_short_inline_quote_keeps_narration() {
        // 旁白为主、只夹一句短引用：整句仍按旁白朗读。
        let text = "他念了一句“阿弥陀佛”就转身走了。";
        let segments = split_segments(text, 160);
        let flags = compute_quote_flags(text, &segments);
        assert!(flags.iter().all(|flag| !flag), "flags={flags:?}");
    }

    #[test]
    fn build_chunks_merges_same_voice_with_limits() {
        let text = "第一句。第二句。第三句。";
        let segments = split_segments(text, 160);
        assert_eq!(segments.len(), 3);
        let voices = vec![
            "苏打".to_string(),
            "苏打".to_string(),
            "冰糖".to_string(),
        ];
        let chunks = build_chunks(&segments, &voices, 180, 4);
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].voice, "苏打");
        assert_eq!(chunks[0].text, "第一句。第二句。");
        assert_eq!(chunks[0].total_chars, 8);
        assert_eq!(chunks[0].segments.len(), 2);
        assert_eq!(chunks[1].voice, "冰糖");
        assert_eq!(chunks[1].text, "第三句。");

        // 片段数上限优先于字数上限。
        let chunks = build_chunks(&segments, &voices, 180, 1);
        assert_eq!(chunks.len(), 3);
    }
}
