//! 跨 FFI 边界的数据结构（统一 JSON + camelCase，C# 侧用 record/class 对应）。

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct BookDto {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    pub cover_path: Option<String>,
    pub chapter_count: i32,
    pub language: Option<String>,
    pub added_at: String,
    pub last_chapter_index: i32,
    pub progress_percent: i32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChapterSummaryDto {
    pub index: i32,
    pub title: String,
    pub char_count: i32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct BookDetailDto {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    pub cover_path: Option<String>,
    pub language: Option<String>,
    pub chapters: Vec<ChapterSummaryDto>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChapterDto {
    pub index: i32,
    pub title: String,
    pub paragraphs: Vec<String>,
    pub char_count: i32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchResultDto {
    pub chapter_index: i32,
    pub chapter_title: String,
    /// 字符偏移，坐标系与阅读页一致（段落用两个换行连接）。
    pub char_offset: i32,
    pub match_length: i32,
    pub snippet: String,
    /// 命中项是否来自章节标题（此时 charOffset = 0）。
    #[serde(default)]
    pub match_in_title: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct TocItemDto {
    pub label: String,
    pub display_label: String,
    pub chapter_index: i32,
    pub char_offset: i32,
    pub is_anchor: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct BookmarkDto {
    pub id: i64,
    pub book_id: String,
    pub chapter_index: i32,
    pub chapter_title: String,
    pub char_offset: i32,
    pub note: Option<String>,
    pub created_at: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct BookmarkInput {
    pub book_id: String,
    pub chapter_index: i32,
    pub char_offset: i32,
    pub note: Option<String>,
}

/// 阅读排版设置（字体/字号/行距/页边距/主题）。
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ReaderSettingsDto {
    pub font_family: String,
    pub font_size: f64,
    pub line_height: f64,
    pub margin: f64,
    /// "dark" | "light" | "sepia"
    pub theme: String,
    /// 跟读：朗读时把阅读进度同步到当前朗读句。
    pub follow_tts: bool,
    /// 逐字跟踪（在句内按音频进度推进高亮）。
    pub word_tracking: bool,
}

impl Default for ReaderSettingsDto {
    fn default() -> Self {
        Self {
            font_family: "Microsoft YaHei UI".to_string(),
            font_size: 18.0,
            line_height: 34.0,
            margin: 36.0,
            theme: "dark".to_string(),
            follow_tts: false,
            word_tracking: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProgressDto {
    pub chapter_index: i32,
    pub char_offset: i32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct VoiceDto {
    pub id: String,
    pub display_name: String,
    pub model_path: String,
    pub language: Option<String>,
    pub quality: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct TtsConfigDto {
    /// "mimo"（默认，在线）或 "piper"（离线备用）
    pub provider: String,
    pub configured: bool,
    pub error: Option<String>,
    pub piper_path: Option<String>,
    pub voices_dir: Option<String>,
    pub espeak_data_dir: Option<String>,
    pub default_voice_id: Option<String>,
    pub mimo_base_url: String,
    pub mimo_model: String,
    pub mimo_voice: String,
    /// 只暴露“是否已配置 Key”，绝不把 Key 返回给前端。
    pub mimo_api_key_set: bool,
    /// 是否启用多音色（AI 自动分角色：旁白/男/女）。
    pub multi_voice: bool,
    /// 第三方角色分析 API（OpenAI 兼容）；留空则使用 MiMo 文本模型。
    pub role_api_base_url: String,
    pub role_api_model: String,
    /// 只暴露是否已配置第三方 Key。
    pub role_api_key_set: bool,
    /// 是否在开始播放前合成完整当前页/章（避免中途因合成跟不上而停顿）。
    pub full_pre_synthesize: bool,
    /// 内部使用：解析后的 API Key。禁止序列化到 JSON / 日志。
    #[serde(skip)]
    pub mimo_api_key: Option<String>,
    #[serde(skip)]
    pub role_api_key: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct TtsConfigInput {
    pub provider: Option<String>,
    pub piper_path: Option<String>,
    pub voices_dir: Option<String>,
    pub espeak_data_dir: Option<String>,
    pub default_voice_id: Option<String>,
    pub mimo_api_key: Option<String>,
    pub mimo_base_url: Option<String>,
    pub mimo_model: Option<String>,
    pub mimo_voice: Option<String>,
    pub multi_voice: Option<bool>,
    pub role_api_base_url: Option<String>,
    pub role_api_model: Option<String>,
    pub role_api_key: Option<String>,
    pub full_pre_synthesize: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct RoleAnalysisInput {
    pub segments: Vec<String>,
    /// 完整段落/章节原文，帮助 AI 根据引号后的“某某说/婶婶的声音”判断说话人。
    pub context: Option<String>,
    /// 每个片段是否处于引号内（跨片段的引号对话据此识别）。
    #[serde(default)]
    pub quote_flags: Vec<bool>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct RoleAnalysisDto {
    pub roles: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct SynthResultDto {
    pub path: String,
    pub cached: bool,
    pub elapsed_ms: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct CancelResultDto {
    pub cancelled: bool,
}
