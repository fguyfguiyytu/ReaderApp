//! TTS 集成：默认使用小米 MiMo-TTS（在线），保留 Piper（离线）作为备用通道。
//!
//! - MiMo：调用 `https://api.xiaomimimo.com/v1/chat/completions`（OpenAI 兼容），
//!   `model=mimo-v2.5-tts`，文本放在 `assistant` 消息中，返回 base64 WAV。
//!   API Key 来源优先级：环境变量 `MIMO_API_KEY` → 本机设置（设置界面填写）。
//! - Piper：调用预编译 `piper.exe`，完全离线。
//! - 两种通道共用 WAV 缓存、合成互斥与取消机制。

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use rusqlite::Connection;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::db;
use crate::error::{AppError, AppResult};
use crate::models::*;
use crate::paths::AppPaths;
use crate::secret;

pub const SETTINGS_KEY: &str = "ttsConfig";

pub const DEFAULT_MIMO_BASE_URL: &str = "https://api.xiaomimimo.com/v1";
pub const DEFAULT_MIMO_MODEL: &str = "mimo-v2.5-tts";
pub const DEFAULT_MIMO_VOICE: &str = "冰糖";
pub const DEFAULT_ROLE_MODEL: &str = "mimo-v2.6-flash";

/// MiMo 预置音色（mimo-v2.5-tts）。字段：voice id、语言、性别。
pub const MIMO_VOICE_PRESETS: &[(&str, &str, &str)] = &[
    ("冰糖", "中文", "女声"),
    ("茉莉", "中文", "女声"),
    ("苏打", "中文", "男声"),
    ("白桦", "中文", "男声"),
    ("Mia", "英文", "女声"),
    ("Chloe", "英文", "女声"),
    ("Milo", "英文", "男声"),
    ("Dean", "英文", "男声"),
];

const MAX_TEXT_CHARS: usize = 30_000;
const PIPER_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct TtsRuntime {
    synth_lock: Mutex<()>,
    current: Mutex<Option<Child>>,
    cancelled: AtomicBool,
}

impl Default for TtsRuntime {
    fn default() -> Self {
        Self {
            synth_lock: Mutex::new(()),
            current: Mutex::new(None),
            cancelled: AtomicBool::new(false),
        }
    }
}

impl TtsRuntime {
    pub fn new() -> Self {
        Self::default()
    }
}

struct ResolvedPaths {
    piper: PathBuf,
    voices_dir: PathBuf,
    espeak_data: PathBuf,
}

fn saved_config(conn: &Connection) -> TtsConfigInput {
    db::get_setting(conn, SETTINGS_KEY)
        .ok()
        .flatten()
        .and_then(|text| serde_json::from_str::<TtsConfigInput>(&text).ok())
        .unwrap_or_default()
}

/// 把 `Some("  ")` 归一化为 `None`。
fn normalize_opt(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn non_empty_path(value: &Option<String>) -> Option<PathBuf> {
    value
        .as_ref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

fn first_file(candidates: &[Option<PathBuf>]) -> Option<PathBuf> {
    candidates
        .iter()
        .flatten()
        .find(|path| path.is_file())
        .cloned()
}

fn first_dir(candidates: &[Option<PathBuf>]) -> Option<PathBuf> {
    candidates
        .iter()
        .flatten()
        .find(|path| path.is_dir())
        .cloned()
}

fn has_onnx(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|entries| {
            entries.flatten().any(|entry| {
                entry
                    .path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case("onnx"))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

fn preferred_voice(dir: &Path) -> Option<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("onnx") {
                path.file_stem()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_string())
            } else {
                None
            }
        })
        .collect();
    names.sort();
    if names.iter().any(|n| n == "zh_CN-huayan-medium") {
        return Some("zh_CN-huayan-medium".to_string());
    }
    names.into_iter().next()
}

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|dir| dir.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn resolve_piper_paths(saved: &TtsConfigInput, paths: &AppPaths) -> Option<ResolvedPaths> {
    let exe = exe_dir();
    let piper = first_file(&[
        non_empty_path(&saved.piper_path),
        std::env::var("PIPER_PATH").ok().map(PathBuf::from),
        Some(paths.piper_dir().join("piper.exe")),
        Some(exe.join("piper").join("piper.exe")),
    ])?;
    let voices_dir = first_dir(&[
        non_empty_path(&saved.voices_dir),
        std::env::var("PIPER_VOICES_DIR").ok().map(PathBuf::from),
        Some(paths.voices_dir()),
        Some(exe.join("voices")),
    ])
    .filter(|dir| has_onnx(dir))?;
    let espeak_data = first_dir(&[
        non_empty_path(&saved.espeak_data_dir),
        std::env::var("PIPER_ESPEAK_DATA").ok().map(PathBuf::from),
        Some(paths.piper_dir().join("espeak-ng-data")),
        Some(exe.join("piper").join("espeak-ng-data")),
    ])?;
    Some(ResolvedPaths {
        piper,
        voices_dir,
        espeak_data,
    })
}

/// API Key 只用于 Rust 内部，禁止序列化/返回给 UI。
///
/// 本机设置里的 Key 以 DPAPI 密文保存（`dpapi:v1:...`），这里统一解密；
/// 历史明文数据仍可读取（`secret::reveal` 会原样返回）。
fn resolve_mimo_api_key(saved: &TtsConfigInput) -> Option<String> {
    std::env::var("MIMO_API_KEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            saved
                .mimo_api_key
                .as_deref()
                .and_then(secret::reveal)
                .and_then(|s| normalize_opt(Some(s)))
        })
}

/// 把明文 Key 加密后写库；加密不可用时退回明文（功能优先）。
fn encrypt_for_storage(value: Option<String>) -> Option<String> {
    let normalized = normalize_opt(value)?;
    Some(secret::protect(&normalized).unwrap_or(normalized))
}

/// 启动时把历史明文 Key 原地迁移为 DPAPI 密文（幂等）。
///
/// 迁移后执行一次 `wal_checkpoint(TRUNCATE)` + `VACUUM`，把旧明文从 WAL 与数据库空闲页里清掉，
/// 并用 `secrets.migrated` 标记确保只做一次。
pub fn migrate_secrets(conn: &Connection) -> AppResult<bool> {
    let mut saved = saved_config(conn);
    let mut changed = false;

    if let Some(value) = saved.mimo_api_key.clone() {
        if !value.trim().is_empty() && !secret::is_protected(&value) {
            if let Some(encrypted) = secret::protect(value.trim()) {
                saved.mimo_api_key = Some(encrypted);
                changed = true;
            }
        }
    }
    if let Some(value) = saved.role_api_key.clone() {
        if !value.trim().is_empty() && !secret::is_protected(&value) {
            if let Some(encrypted) = secret::protect(value.trim()) {
                saved.role_api_key = Some(encrypted);
                changed = true;
            }
        }
    }

    if changed {
        let text = serde_json::to_string(&saved)
            .map_err(|e| AppError::new("JSON", format!("TTS 配置序列化失败：{e}")))?;
        db::set_setting(conn, SETTINGS_KEY, &text)?;
    }

    // 首次迁移（或旧库尚未标记）时清理残留明文。
    let needs_cleanup = changed || db::get_setting(conn, SECRETS_MIGRATED_KEY)?.is_none();
    if needs_cleanup {
        // 先 VACUUM 重写数据库页，再截断 WAL，确保旧明文不残留在 -wal/空闲页里。
        let _ = conn.execute_batch("VACUUM;");
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        let _ = db::set_setting(conn, SECRETS_MIGRATED_KEY, "1");
    }
    Ok(changed)
}

/// 标记“旧明文已迁移并清理过一次”。
const SECRETS_MIGRATED_KEY: &str = "secrets.migrated";

fn provider_name(saved: &TtsConfigInput) -> String {
    if let Some(provider) = saved
        .provider
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| s == "mimo" || s == "piper")
    {
        return provider;
    }
    // 便于测试/脚本强制切换通道；未显式配置 provider 时生效。
    match std::env::var("READER_TTS_PROVIDER")
        .ok()
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("piper") => "piper".to_string(),
        _ => "mimo".to_string(),
    }
}

/// 解析当前 TTS 配置（`configured=false` 时带中文提示，UI 据此禁用朗读）。
pub fn resolve_config(conn: &Connection, paths: &AppPaths) -> TtsConfigDto {
    let saved = saved_config(conn);
    let provider = provider_name(&saved);
    let piper = resolve_piper_paths(&saved, paths);

    let mimo_base_url = normalize_opt(saved.mimo_base_url.clone())
        .or_else(|| {
            std::env::var("MIMO_BASE_URL")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| DEFAULT_MIMO_BASE_URL.to_string())
        .trim_end_matches('/')
        .to_string();
    let mimo_model = normalize_opt(saved.mimo_model.clone())
        .or_else(|| {
            std::env::var("MIMO_MODEL")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| DEFAULT_MIMO_MODEL.to_string());
    let mimo_voice =
        normalize_opt(saved.mimo_voice.clone()).unwrap_or_else(|| DEFAULT_MIMO_VOICE.to_string());
    let mimo_api_key = resolve_mimo_api_key(&saved);
    let mimo_api_key_set = mimo_api_key.is_some();
    let role_api_base_url = normalize_opt(saved.role_api_base_url.clone())
        .or_else(|| {
            std::env::var("ROLE_API_BASE_URL")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_default()
        .trim_end_matches('/')
        .to_string();
    let role_api_model = normalize_opt(saved.role_api_model.clone())
        .or_else(|| {
            std::env::var("ROLE_API_MODEL")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_default();
    let role_api_key = std::env::var("ROLE_API_KEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            saved
                .role_api_key
                .as_deref()
                .and_then(secret::reveal)
                .and_then(|s| normalize_opt(Some(s)))
        });
    let role_api_key_set = role_api_key.is_some();
    let mimo_ready = mimo_api_key_set && !mimo_base_url.is_empty() && !mimo_model.is_empty();
    let piper_ready = piper.is_some();

    let (configured, error) = if provider == "piper" {
        if piper_ready {
            (true, None)
        } else {
            (
                false,
                Some(
                    "未找到 Piper 运行时或语音模型。请运行 scripts\\setup-piper.ps1，或在“朗读设置”中指定路径。"
                        .to_string(),
                ),
            )
        }
    } else if mimo_ready {
        (true, None)
    } else {
        (
            false,
            Some(
                "未配置小米 MiMo API Key：请设置环境变量 MIMO_API_KEY，或在“朗读设置”中填写。"
                    .to_string(),
            ),
        )
    };

    let default_voice_id = if provider == "mimo" {
        Some(mimo_voice.clone())
    } else {
        piper
            .as_ref()
            .and_then(|resolved| preferred_voice(&resolved.voices_dir))
    };

    TtsConfigDto {
        provider,
        configured,
        error,
        piper_path: piper
            .as_ref()
            .map(|resolved| resolved.piper.to_string_lossy().to_string()),
        voices_dir: piper
            .as_ref()
            .map(|resolved| resolved.voices_dir.to_string_lossy().to_string()),
        espeak_data_dir: piper
            .as_ref()
            .map(|resolved| resolved.espeak_data.to_string_lossy().to_string()),
        default_voice_id,
        mimo_base_url,
        mimo_model,
        mimo_voice,
        mimo_api_key_set,
        multi_voice: saved.multi_voice.unwrap_or(false),
        role_api_base_url,
        role_api_model,
        role_api_key_set,
        full_pre_synthesize: saved.full_pre_synthesize.unwrap_or(false),
        mimo_api_key,
        role_api_key,
    }
}

/// 更新并持久化 TTS 配置（只覆盖传入的字段；API Key 传空字符串表示清除）。
pub fn set_config(conn: &Connection, paths: &AppPaths, json_text: &str) -> AppResult<TtsConfigDto> {
    let incoming: TtsConfigInput = serde_json::from_str(json_text)
        .map_err(|e| AppError::new("INVALID_ARG", format!("配置 JSON 无效：{e}")))?;
    let mut saved = saved_config(conn);

    if let Some(provider) = incoming.provider {
        let provider = provider.trim().to_ascii_lowercase();
        if provider != "mimo" && provider != "piper" {
            return Err(AppError::new(
                "INVALID_ARG",
                "TTS provider 只能是 mimo 或 piper",
            ));
        }
        saved.provider = Some(provider);
    }
    if let Some(value) = incoming.piper_path {
        saved.piper_path = normalize_opt(Some(value));
    }
    if let Some(value) = incoming.voices_dir {
        saved.voices_dir = normalize_opt(Some(value));
    }
    if let Some(value) = incoming.espeak_data_dir {
        saved.espeak_data_dir = normalize_opt(Some(value));
    }
    if let Some(value) = incoming.default_voice_id {
        saved.default_voice_id = normalize_opt(Some(value));
    }
    if let Some(value) = incoming.mimo_api_key {
        // 空字符串表示清除；非空则 DPAPI 加密后写库（明文不落盘）。
        saved.mimo_api_key = encrypt_for_storage(Some(value));
    }
    if let Some(value) = incoming.mimo_base_url {
        saved.mimo_base_url = normalize_opt(Some(value));
    }
    if let Some(value) = incoming.mimo_model {
        saved.mimo_model = normalize_opt(Some(value));
    }
    if let Some(value) = incoming.mimo_voice {
        saved.mimo_voice = normalize_opt(Some(value));
    }
    if let Some(value) = incoming.multi_voice {
        saved.multi_voice = Some(value);
    }
    if let Some(value) = incoming.role_api_base_url {
        saved.role_api_base_url = normalize_opt(Some(value));
    }
    if let Some(value) = incoming.role_api_model {
        saved.role_api_model = normalize_opt(Some(value));
    }
    if let Some(value) = incoming.role_api_key {
        saved.role_api_key = encrypt_for_storage(Some(value));
    }
    if let Some(value) = incoming.full_pre_synthesize {
        saved.full_pre_synthesize = Some(value);
    }

    let text = serde_json::to_string(&saved)?;
    db::set_setting(conn, SETTINGS_KEY, &text)?;
    Ok(resolve_config(conn, paths))
}

fn voice_meta(model: &Path) -> (Option<String>, Option<String>, Option<String>) {
    let json_path = PathBuf::from(format!("{}.json", model.to_string_lossy()));
    let Ok(text) = fs::read_to_string(&json_path) else {
        return (None, None, None);
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return (None, None, None);
    };
    let language = value
        .get("language")
        .and_then(|v| {
            v.get("name_native")
                .or_else(|| v.get("code"))
                .or_else(|| v.get("name_english"))
        })
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let quality = value
        .get("audio")
        .and_then(|v| v.get("quality"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let dataset = value
        .get("dataset")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    (language, quality, dataset)
}

/// 返回当前通道的可用音色：MiMo 为预置音色列表，Piper 为 voices 目录扫描结果。
pub fn list_voices(conn: &Connection, paths: &AppPaths) -> Vec<VoiceDto> {
    let config = resolve_config(conn, paths);
    if config.provider == "mimo" {
        return MIMO_VOICE_PRESETS
            .iter()
            .map(|(id, language, gender)| VoiceDto {
                id: id.to_string(),
                display_name: format!("{language} · {id}（{gender}）"),
                model_path: String::new(),
                language: Some(language.to_string()),
                quality: Some(gender.to_string()),
            })
            .collect();
    }

    let Some(dir) = config.voices_dir.as_deref().map(PathBuf::from) else {
        return Vec::new();
    };
    let mut voices = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let model = entry.path();
            if model.extension().and_then(|e| e.to_str()) != Some("onnx") {
                continue;
            }
            let Some(stem) = model.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let (language, quality, dataset) = voice_meta(&model);
            let mut display = stem.to_string();
            if let Some(lang) = &language {
                display = format!("{lang} · {stem}");
            }
            if let Some(dataset) = &dataset {
                display = format!("{display} · {dataset}");
            }
            voices.push(VoiceDto {
                id: stem.to_string(),
                display_name: display,
                model_path: model.to_string_lossy().to_string(),
                language,
                quality,
            });
        }
    }
    voices.sort_by(|a, b| a.id.cmp(&b.id));
    voices
}

fn hex_sha256(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn is_wav(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if metadata.len() <= 44 {
        return false;
    }
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut header = [0u8; 12];
    file.read_exact(&mut header).is_ok() && &header[0..4] == b"RIFF" && &header[8..12] == b"WAVE"
}

fn summarize_log(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return "（无错误输出）".to_string();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    let start = chars.len().saturating_sub(240);
    chars[start..].iter().collect::<String>().replace('\n', " ")
}

fn parse_mimo_error(body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(message) = value
            .pointer("/error/message")
            .and_then(|v| v.as_str())
            .or_else(|| value.get("message").and_then(|v| v.as_str()))
        {
            return message.to_string();
        }
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return "（无错误详情）".to_string();
    }
    let chars: Vec<char> = trimmed.chars().take(240).collect();
    chars.iter().collect()
}

/// 解析角色分析结果；失败返回 None，由上层回退规则判断。
///
/// 兼容性改进：接受数组、`{"roles":[...]}`、对象数组（`{"role":"male"}`），
/// 以及“旁白/叙述/男声/女声/老人”等中文标签；无法识别的角色按旁白处理。
fn normalize_role(raw: &str) -> Option<&'static str> {
    let text = raw
        .trim()
        .trim_matches(|ch: char| {
            matches!(
                ch,
                '"' | '\'' | '`' | '[' | ']' | '{' | '}' | ',' | '.' | ':' | '：' | '，' | '。'
            )
        })
        .to_lowercase();
    if text.is_empty() {
        return None;
    }
    if text.contains("旁白")
        || text.contains("叙述")
        || text.contains("解说")
        || text.contains("narration")
        || text == "narrator"
        || text == "n"
        || text == "none"
        || text == "neutral"
    {
        return Some("narrator");
    }
    if text.contains("老妇")
        || text.contains("老奶奶")
        || text.contains("老太太")
        || text.contains("elder_female")
        || text.contains("elderly female")
    {
        return Some("elder_female");
    }
    if text.contains("老人")
        || text.contains("年长")
        || text.contains("elder")
        || text.contains("elderly")
    {
        return Some("elder_male");
    }
    if text.contains("儿童")
        || text.contains("小孩")
        || text.contains("孩子")
        || text.contains("child")
        || text.contains("kid")
    {
        return Some("child");
    }
    if text.contains("女") || text.contains("female") || text == "f" || text == "woman" {
        return Some("female");
    }
    if text.contains("男") || text.contains("male") || text == "m" || text == "man" {
        return Some("male");
    }
    None
}

fn parse_role_json(body: &str) -> Option<Vec<String>> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let content = value
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())?;
    let start = content.find('[')?;
    let end = content.rfind(']')?;
    if end <= start {
        return None;
    }
    let array: serde_json::Value = serde_json::from_str(&content[start..=end]).ok()?;
    let items = array.as_array()?;
    let mut roles = Vec::with_capacity(items.len());
    for item in items {
        let raw = match item {
            serde_json::Value::String(text) => text.as_str(),
            serde_json::Value::Object(map) => map
                .get("role")
                .or_else(|| map.get("label"))
                .or_else(|| map.get("type"))
                .and_then(|value| value.as_str())
                .unwrap_or_default(),
            _ => return None,
        };
        roles.push(normalize_role(raw).unwrap_or("narrator").to_string());
    }
    if roles.is_empty() {
        None
    } else {
        Some(roles)
    }
}

const FEMALE_HINTS: &[&str] = &[
    "她", "母亲", "妈妈", "婶婶", "阿姨", "姐姐", "妹妹", "奶奶", "外婆", "女孩", "女人",
    "姑娘", "少女", "女子", "妻子", "夫人", "小姐",
];
const MALE_HINTS: &[&str] = &[
    "他", "父亲", "爸爸", "叔叔", "哥哥", "弟弟", "爷爷", "外公", "男孩", "男人", "少年",
    "男子", "丈夫", "先生", "老头", "老爷子",
];

/// 找出一段文字里**最后出现**的性别线索（越靠近对白越可能是说话人）。
fn last_gender_mention(text: &str) -> Option<&'static str> {
    let mut female_at: Option<usize> = None;
    let mut male_at: Option<usize> = None;
    for hint in FEMALE_HINTS {
        if let Some(position) = text.rfind(hint) {
            female_at = Some(female_at.map_or(position, |current| current.max(position)));
        }
    }
    for hint in MALE_HINTS {
        if let Some(position) = text.rfind(hint) {
            male_at = Some(male_at.map_or(position, |current| current.max(position)));
        }
    }
    match (female_at, male_at) {
        (Some(female), Some(male)) => {
            if female >= male {
                Some("female")
            } else {
                Some("male")
            }
        }
        (Some(_), None) => Some("female"),
        (None, Some(_)) => Some("male"),
        (None, None) => None,
    }
}

/// 从“提示语”里判断说话人性别：`她低声说`、`他问道`、`母亲的声音` 等。
///
/// 比“附近出现过他/她”更精确：优先看说/道/问等动词前 1~4 个字符。
fn attribution_gender(after: &str) -> Option<&'static str> {
    const VERBS: &[&str] = &[
        "说道", "说", "道", "问道", "问", "喊道", "喊", "叫道", "叫", "答道", "答", "回答",
        "开口", "低声", "轻声", "声音", "笑道", "笑着", "叹道", "嘀咕", "嘟囔", "解释道",
    ];
    for verb in VERBS {
        let mut search_from = 0;
        while let Some(relative) = after[search_from..].find(verb) {
            let position = search_from + relative;
            let before: String = after[..position]
                .chars()
                .rev()
                .take(6)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            if let Some(gender) = last_gender_mention(&before) {
                return Some(gender);
            }
            search_from = position + verb.len();
            if search_from >= after.len() {
                break;
            }
        }
    }
    last_gender_mention(after)
}

/// 规则回退：用“最近的性别线索 + 提示语”划分旁白与男女对话。
///
/// 准确率改进：不再整段统计“出现过他/她”（容易被他/她混杂的旁白带偏），
/// 而是取离对白最近的性别线索；仍无法判断时才交替猜测男女。
fn infer_dialogue_role(context: &str, segments: &[String], index: usize) -> (&'static str, bool) {
    let segment = &segments[index];
    let window = match context.find(segment) {
        Some(position) => {
            let start = context[..position]
                .char_indices()
                .rev()
                .nth(180)
                .map(|(i, _)| i)
                .unwrap_or(0);
            let end = (position + segment.len() + 260).min(context.len());
            context.get(start..end).unwrap_or(context)
        }
        None => context,
    };
    // 1) 先看离对白最近的提示语（“她轻声说”之类）。
    if let Some(gender) = attribution_gender(window) {
        return (gender, true);
    }
    // 2) 再看对白片段自身与前后最近的性别线索。
    if let Some(gender) = last_gender_mention(segment) {
        return (gender, true);
    }
    if let Some(gender) = last_gender_mention(window) {
        return (gender, true);
    }
    // 3) 仍无法判断：交替男女，至少避免整章同一声线。
    (if index % 2 == 0 { "female" } else { "male" }, false)
}

fn infer_attribution_role(
    context: &str,
    segments: &[String],
    start: usize,
    end: usize,
) -> Option<&'static str> {
    let first = segments.get(start)?;
    let last = segments.get(end.checked_sub(1)?)?;
    let first_position = context.find(first)?;
    let last_relative = context[first_position..].find(last)?;
    let last_position = first_position + last_relative;
    let after: String = context[last_position + last.len()..]
        .chars()
        .take(80)
        .collect();
    // 优先看引号后的提示语（“婶婶的声音在隔壁响起”“他低声说”）。
    if let Some(gender) = attribution_gender(&after) {
        return Some(gender);
    }
    let before_start = context[..first_position]
        .char_indices()
        .rev()
        .nth(60)
        .map(|(index, _)| index)
        .unwrap_or(0);
    let before = &context[before_start..first_position];
    if let Some(gender) = attribution_gender(before) {
        return Some(gender);
    }
    // 兜底：引号前最近的性别线索。
    last_gender_mention(before)
}

fn unify_quote_roles(
    roles: &mut [String],
    quote_flags: &[bool],
    segments: &[String],
    context: &str,
) {
    let mut index = 0;
    while index < roles.len() {
        if !quote_flags.get(index).copied().unwrap_or(false) {
            index += 1;
            continue;
        }
        let start = index;
        while index < roles.len() && quote_flags.get(index).copied().unwrap_or(false) {
            index += 1;
        }
        let end = index;
        // 优先看引号后的“婶婶/他/声音”等说话人提示，比模型逐句判断更可靠。
        let chosen = if let Some(role) = infer_attribution_role(context, segments, start, end) {
            role.to_string()
        } else {
            let inferred = infer_dialogue_role(context, segments, start);
            if inferred.1 {
                inferred.0.to_string()
            } else {
                roles[start..end]
                    .iter()
                    .find(|role| role.as_str() != "narrator")
                    .cloned()
                    .unwrap_or_else(|| inferred.0.to_string())
            }
        };
        // 同一段引号里的连续片段必须使用同一个角色，避免一句里频繁换声。
        for role in &mut roles[start..end] {
            *role = chosen.clone();
        }
    }
}

fn heuristic_roles(segments: &[String], context: &str, quote_flags: &[bool]) -> Vec<String> {
    let mut roles = Vec::with_capacity(segments.len());
    for (index, _segment) in segments.iter().enumerate() {
        let has_dialogue = quote_flags.get(index).copied().unwrap_or(false);
        if !has_dialogue {
            roles.push("narrator".to_string());
        } else {
            roles.push(infer_dialogue_role(context, segments, index).0.to_string());
        }
    }
    roles
}

/// 截取首尾片段附近的原文作为模型上下文：比整章更聚焦，也避免超长被截断。
fn focused_context(context: &str, segments: &[String], before: usize, after: usize) -> String {
    let (Some(first), Some(last)) = (segments.first(), segments.last()) else {
        return context.to_string();
    };
    let Some(first_position) = context.find(first.as_str()) else {
        return context.to_string();
    };
    let last_position = context[first_position..]
        .rfind(last.as_str())
        .map(|relative| first_position + relative)
        .unwrap_or(first_position);
    let start = context[..first_position]
        .char_indices()
        .rev()
        .nth(before)
        .map(|(index, _)| index)
        .unwrap_or(0);
    let mut end = last_position + last.len();
    if end > context.len() {
        end = context.len();
    }
    let tail: String = context[end..].chars().take(after).collect();
    let mut result = String::with_capacity(end - start + tail.len());
    result.push_str(&context[start..end]);
    result.push_str(&tail);
    result
}

fn mimo_agent() -> AppResult<ureq::Agent> {
    let tls_connector = ureq::native_tls::TlsConnector::new()
        .map_err(|e| AppError::new("TTS_TLS", format!("初始化系统 TLS 失败：{e}")))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(tls_connector))
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(90))
        .build())
}

/// 用第三方 OpenAI 兼容 API（优先）或 MiMo 文本模型判断每句角色。
/// 配置不完整/接口失败时回退到规则判断，保证朗读仍可用。
pub fn analyze_roles(
    conn: &Connection,
    paths: &AppPaths,
    segments: &[String],
    context: &str,
    quote_flags: &[bool],
) -> AppResult<Vec<String>> {
    let config = resolve_config(conn, paths);
    if segments.is_empty() {
        return Ok(Vec::new());
    }
    let mut fallback = heuristic_roles(segments, context, quote_flags);
    unify_quote_roles(&mut fallback, quote_flags, segments, context);

    let third_party_ready = !config.role_api_base_url.is_empty()
        && !config.role_api_model.is_empty()
        && config.role_api_key.is_some();
    let (base_url, model, api_key, use_bearer) = if third_party_ready {
        (
            config.role_api_base_url.clone(),
            config.role_api_model.clone(),
            config
                .role_api_key
                .as_deref()
                .unwrap_or_default()
                .to_string(),
            true,
        )
    } else {
        let Some(mimo_key) = config.mimo_api_key.as_deref() else {
            return Ok(fallback);
        };
        let model = std::env::var("MIMO_ROLE_MODEL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_ROLE_MODEL.to_string());
        (
            config.mimo_base_url.clone(),
            model,
            mimo_key.to_string(),
            false,
        )
    };

    let segment_items: Vec<serde_json::Value> = segments
        .iter()
        .enumerate()
        .map(|(index, text)| {
            json!({
                "index": index,
                "inQuote": quote_flags.get(index).copied().unwrap_or(false),
                "text": text
            })
        })
        .collect();
    // 只给模型“这一段附近”的上下文，避免整章过长导致注意力稀释/被截断。
    let focused = focused_context(context, segments, 1600, 1600);
    let system_prompt = "你是中文有声书导演，任务非常明确：判断每个朗读片段是旁白还是角色对白，并给出对白角色的性别/年龄。\n\
输入 JSON：context 是原文（含旁白与对白），segments 是顺序切分的片段，每项含 index、inQuote（是否处于对白引号内）、text。\n\
输出：与 segments 等长的 JSON 字符串数组，元素只能是 narrator/male/female/child/elder_male/elder_female。\n\
核心规则：\n\
1) 旁白优先：只要片段是叙述、描写、心理活动、动作、环境、提示语（如“他说”“她叹了口气”），一律 narrator。不要因为片段里出现“他/她/名字”就判成角色。\n\
2) inQuote=true 表示这是角色直接说出口的话（不含“他说”这类提示语），必须判成某个角色的声音，并根据上下文中的说话人（如“婶婶的声音响起”“他低声说”“母亲问”）判断 male/female/child/elder_*；无法判断时用 male，不要用 narrator。\n\
3) inQuote=false 的片段一律 narrator（除非该句是明显的对话转述且上下文能确定说话人，但优先 narrator）。\n\
4) 引号里只是被引用的词/术语/书名/口号（如“GG”“内卷”《小说绘》）时仍是旁白，用 narrator。\n\
5) 同一段连续对白只能有一个说话人；不要把一句话拆成不同角色。\n\
6) 输出必须严格是 JSON 数组，不要解释、不要 Markdown、不要额外对象。\n\
示例：\n\
输入 context：“快跑！”他喊道。她愣了一下。 segments：[{index:0,inQuote:true,text:“快跑！”},{index:1,inQuote:false,text:他喊道。},{index:2,inQuote:false,text:她愣了一下。}]\n\
输出：[\"male\",\"narrator\",\"narrator\"]";
    let body = json!({
        "model": model,
        "messages": [
            {
                "role": "system",
                "content": system_prompt
            },
            {
                "role": "user",
                "content": json!({
                    "context": focused,
                    "segments": segment_items
                }).to_string()
            }
        ],
        "temperature": 0.0,
        "stream": false
    });
    let agent = match mimo_agent() {
        Ok(agent) => agent,
        Err(_) => return Ok(fallback),
    };
    let base = base_url.trim_end_matches('/');
    let url = if base.ends_with("/chat/completions") {
        base.to_string()
    } else {
        format!("{base}/chat/completions")
    };
    let mut request = agent
        .post(&url)
        .set("Content-Type", "application/json");
    request = if use_bearer {
        request.set("Authorization", &format!("Bearer {api_key}"))
    } else {
        request.set("api-key", &api_key)
    };
    match request.send_json(&body) {
        Ok(response) => {
            let body_text = response.into_string().unwrap_or_default();
            match parse_role_json(&body_text) {
                Some(mut roles) if roles.len() == segments.len() => {
                    // 同一段引号对话只允许一个角色，避免逐句切换音色。
                    unify_quote_roles(&mut roles, quote_flags, segments, context);
                    // 非对话引号片段（叙述、被引用的词/术语）一律用旁白，防止行文里的 “GG” 也换声。
                    for (index, role) in roles.iter_mut().enumerate() {
                        if !quote_flags.get(index).copied().unwrap_or(false) {
                            *role = "narrator".to_string();
                        }
                    }
                    Ok(roles)
                }
                _ => Ok(fallback),
            }
        }
        Err(_) => Ok(fallback),
    }
}

/// 合成入口（CLI 使用）。
#[allow(dead_code)]
pub fn synthesize(
    conn: &Connection,
    paths: &AppPaths,
    runtime: &TtsRuntime,
    text: &str,
    voice_id: &str,
    length_scale: f64,
) -> AppResult<SynthResultDto> {
    let config = resolve_config(conn, paths);
    synthesize_with_config(paths, runtime, &config, text, voice_id, length_scale)
}

/// 清理要送去合成的文本：
/// - 去掉引号、括号、书名号等会被某些 TTS 读成“引号/括号”的符号；
/// - 去掉句首/句尾的标点，避免句号、问号等被朗读；
/// - 保留句内逗号、顿号等用于自然停顿的标点。
fn clean_speech_text(input: &str) -> String {
    fn is_dropped(c: char) -> bool {
        matches!(
            c,
            '"' | '\''
                | '“' | '”'
                | '‘' | '’'
                | '「' | '」'
                | '『' | '』'
                | '《' | '》'
                | '〈' | '〉'
                | '（' | '）'
                | '(' | ')'
                | '【' | '】'
                | '[' | ']'
        )
    }

    fn is_edge_punctuation(c: char) -> bool {
        matches!(
            c,
            '，' | ',' | '。' | '.' | '、' | '；' | ';' | '：' | ':' | '！' | '!'
                | '？' | '?' | '…' | '—' | '－' | '-' | '·' | '～' | '~'
        )
    }

    let without_symbols: String = input.chars().filter(|c| !is_dropped(*c)).collect();
    let trimmed = without_symbols.trim();
    trimmed
        .trim_start_matches(|c: char| is_edge_punctuation(c) || c.is_whitespace())
        .trim_end_matches(|c: char| is_edge_punctuation(c) || c.is_whitespace())
        .trim()
        .to_string()
}

/// 合成入口（FFI 使用）：配置已在外部解析，避免合成期间占用数据库锁。
pub fn synthesize_with_config(
    paths: &AppPaths,
    runtime: &TtsRuntime,
    config: &TtsConfigDto,
    text: &str,
    voice_id: &str,
    length_scale: f64,
) -> AppResult<SynthResultDto> {
    let cleaned = clean_speech_text(text);
    let text = cleaned.as_str();
    if text.is_empty() {
        return Err(AppError::new("INVALID_ARG", "朗读文本为空（仅包含标点或空白）"));
    }
    let char_count = text.chars().count();
    if char_count > MAX_TEXT_CHARS {
        return Err(AppError::new(
            "TEXT_TOO_LONG",
            format!("文本过长（{char_count} 字），请分段朗读"),
        ));
    }
    if !config.configured {
        return Err(AppError::new(
            "TTS_CONFIG",
            config
                .error
                .clone()
                .unwrap_or_else(|| "TTS 未配置".to_string()),
        ));
    }

    let scale = if length_scale.is_finite() {
        length_scale.clamp(0.5, 2.0)
    } else {
        1.0
    };
    let voice = if voice_id.trim().is_empty() {
        config.default_voice_id.clone().unwrap_or_default()
    } else {
        voice_id.trim().to_string()
    };

    let cache_dir = paths.tts_cache_dir();
    fs::create_dir_all(&cache_dir)?;
    let key = format!(
        "{}|{}|{}|{}|{}|{}|{:.3}",
        config.provider,
        text,
        voice,
        config.mimo_model,
        config.mimo_base_url,
        config.mimo_voice,
        scale
    );
    let hash = hex_sha256(key.as_bytes());
    let output = cache_dir.join(format!("{hash}.wav"));
    if is_wav(&output) {
        return Ok(SynthResultDto {
            path: output.to_string_lossy().to_string(),
            cached: true,
            elapsed_ms: 0,
        });
    }

    runtime.cancelled.store(false, Ordering::SeqCst);
    let started = Instant::now();

    // MiMo 走 HTTP，允许「当前章合成」与「下一章预合成」并行，避免预合成抢锁导致播放断音。
    // Piper 是本地进程/CPU 密集型，仍保持串行。
    let result = if config.provider == "mimo" {
        synthesize_mimo(config, runtime, text, &voice, scale, &output)
    } else {
        let _guard = runtime
            .synth_lock
            .try_lock()
            .map_err(|_| AppError::new("TTS_BUSY", "正在合成语音，请稍候"))?;
        synthesize_piper(config, runtime, text, &voice, scale, &output)
    };

    if let Err(error) = result {
        let _ = fs::remove_file(&output);
        if runtime.cancelled.load(Ordering::SeqCst) {
            return Err(AppError::new("TTS_CANCELLED", "朗读已取消"));
        }
        return Err(error);
    }
    if runtime.cancelled.load(Ordering::SeqCst) {
        let _ = fs::remove_file(&output);
        return Err(AppError::new("TTS_CANCELLED", "朗读已取消"));
    }
    if !is_wav(&output) {
        let _ = fs::remove_file(&output);
        return Err(AppError::new("TTS_FAILED", "TTS 未生成有效的 WAV 文件"));
    }

    Ok(SynthResultDto {
        path: output.to_string_lossy().to_string(),
        cached: false,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

// ---------------- 小米 MiMo TTS ----------------

fn synthesize_mimo(
    config: &TtsConfigDto,
    runtime: &TtsRuntime,
    text: &str,
    voice: &str,
    length_scale: f64,
    output: &Path,
) -> AppResult<()> {
    let api_key = config
        .mimo_api_key
        .as_deref()
        .ok_or_else(|| AppError::new("TTS_CONFIG", "未配置 MiMo API Key"))?;

    let mut messages: Vec<serde_json::Value> = Vec::new();
    let speed = 1.0 / length_scale;
    if (speed - 1.0).abs() > 0.05 {
        messages.push(json!({
            "role": "user",
            "content": format!("请用约 {:.2} 倍速自然朗读，保持清晰发音和自然停顿。", speed)
        }));
    }
    messages.push(json!({ "role": "assistant", "content": text }));

    let mut audio = json!({ "format": "wav" });
    // 仅预置音色模型支持 voice；音色克隆/设计模型不使用该字段。
    if config.mimo_model == DEFAULT_MIMO_MODEL && !voice.is_empty() {
        audio["voice"] = json!(voice);
    }
    let body = json!({
        "model": config.mimo_model,
        "messages": messages,
        "audio": audio,
        "stream": false
    });

    let tls_connector = ureq::native_tls::TlsConnector::new()
        .map_err(|e| AppError::new("TTS_TLS", format!("初始化系统 TLS 失败：{e}")))?;
    let agent = ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(tls_connector))
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(120))
        .build();
    let url = format!(
        "{}/chat/completions",
        config.mimo_base_url.trim_end_matches('/')
    );

    let mut attempt = 0u32;
    loop {
        attempt += 1;
        if runtime.cancelled.load(Ordering::SeqCst) {
            return Err(AppError::new("TTS_CANCELLED", "朗读已取消"));
        }

        let response = agent
            .post(&url)
            .set("api-key", api_key)
            .set("Content-Type", "application/json")
            .send_json(&body);

        match response {
            Ok(response) => {
                let body_text = response.into_string().unwrap_or_default();
                if runtime.cancelled.load(Ordering::SeqCst) {
                    return Err(AppError::new("TTS_CANCELLED", "朗读已取消"));
                }
                let value: serde_json::Value = serde_json::from_str(&body_text).map_err(|e| {
                    AppError::new(
                        "TTS_FAILED",
                        format!(
                            "无法解析 MiMo 返回：{e}；响应：{}",
                            parse_mimo_error(&body_text)
                        ),
                    )
                })?;
                let data = value
                    .pointer("/choices/0/message/audio/data")
                    .and_then(|v| v.as_str())
                    .or_else(|| {
                        value
                            .pointer("/choices/0/message/audio/base64")
                            .and_then(|v| v.as_str())
                    })
                    .ok_or_else(|| {
                        AppError::new(
                            "TTS_FAILED",
                            format!("MiMo 返回中没有音频数据：{}", parse_mimo_error(&body_text)),
                        )
                    })?;
                // 兼容 data URI 前缀和换行。
                let cleaned: String = data
                    .rsplit(',')
                    .next()
                    .unwrap_or(data)
                    .chars()
                    .filter(|ch| !ch.is_whitespace())
                    .collect();
                let bytes = BASE64.decode(cleaned.as_bytes()).map_err(|e| {
                    AppError::new("TTS_FAILED", format!("MiMo 音频 base64 解码失败：{e}"))
                })?;
                if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
                    return Err(AppError::new(
                        "TTS_FAILED",
                        format!("MiMo 返回的音频不是有效 WAV（{} 字节）", bytes.len()),
                    ));
                }
                fs::write(output, &bytes)
                    .map_err(|e| AppError::new("IO", format!("保存 MiMo 音频失败：{e}")))?;
                return Ok(());
            }
            Err(ureq::Error::Status(code, response)) => {
                let body_text = response.into_string().unwrap_or_default();
                let message = parse_mimo_error(&body_text);
                if (code == 429 || code >= 500) && attempt < 3 {
                    std::thread::sleep(Duration::from_secs(1u64 << attempt));
                    continue;
                }
                return Err(AppError::new(
                    "TTS_FAILED",
                    format!("MiMo 语音合成失败（HTTP {code}）：{message}"),
                ));
            }
            Err(ureq::Error::Transport(error)) => {
                if attempt < 3 {
                    std::thread::sleep(Duration::from_secs(1u64 << attempt));
                    continue;
                }
                return Err(AppError::new(
                    "TTS_NETWORK",
                    format!("无法连接 MiMo 服务：{error}"),
                ));
            }
        }
    }
}

// ---------------- Piper 离线 TTS（备用通道） ----------------

fn synthesize_piper(
    config: &TtsConfigDto,
    runtime: &TtsRuntime,
    text: &str,
    voice: &str,
    length_scale: f64,
    output: &Path,
) -> AppResult<()> {
    if voice.is_empty() {
        return Err(AppError::new("TTS_VOICE", "没有可用的 Piper 语音模型"));
    }
    if voice.contains('/') || voice.contains('\\') || voice.contains("..") {
        return Err(AppError::new("TTS_VOICE", "语音标识非法"));
    }
    let piper = config
        .piper_path
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| AppError::new("TTS_CONFIG", "未找到 Piper 可执行文件"))?;
    let voices_dir = config
        .voices_dir
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| AppError::new("TTS_CONFIG", "未找到 Piper 语音目录"))?;
    let espeak_data = config
        .espeak_data_dir
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| AppError::new("TTS_CONFIG", "未找到 espeak-ng-data 目录"))?;
    let voice_path = voices_dir.join(format!("{voice}.onnx"));
    if !voice_path.is_file() {
        return Err(AppError::new(
            "TTS_VOICE",
            format!("语音模型不存在：{}", voice_path.display()),
        ));
    }

    let log_path = output.with_extension("log");
    let log_file = File::create(&log_path)
        .map_err(|e| AppError::new("IO", format!("无法创建 Piper 日志文件：{e}")))?;

    let mut command = Command::new(&piper);
    command
        .arg("--model")
        .arg(&voice_path)
        .arg("--output_file")
        .arg(output)
        .arg("--length_scale")
        .arg(format!("{length_scale:.3}"))
        .arg("--sentence_silence")
        .arg("0.2")
        .arg("--espeak_data")
        .arg(&espeak_data)
        .arg("--quiet")
        .current_dir(piper.parent().unwrap_or_else(|| Path::new(".")))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::from(log_file));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = command
        .spawn()
        .map_err(|e| AppError::new("TTS_SPAWN", format!("无法启动 Piper：{e}")))?;

    if let Some(mut stdin) = child.stdin.take() {
        if let Err(e) = stdin.write_all(text.as_bytes()) {
            let _ = child.kill();
            return Err(AppError::new(
                "TTS_PIPE",
                format!("向 Piper 写入文本失败：{e}"),
            ));
        }
    }

    {
        let mut current = runtime
            .current
            .lock()
            .map_err(|_| AppError::new("TTS_STATE", "TTS 状态锁失效"))?;
        *current = Some(child);
    }

    let started = Instant::now();
    let mut cancelled = false;
    let mut timed_out = false;
    loop {
        if runtime.cancelled.load(Ordering::SeqCst) {
            cancelled = true;
            break;
        }
        if started.elapsed() > PIPER_TIMEOUT {
            timed_out = true;
            break;
        }
        let mut finished = false;
        {
            let mut current = runtime
                .current
                .lock()
                .map_err(|_| AppError::new("TTS_STATE", "TTS 状态锁失效"))?;
            if let Some(child) = current.as_mut() {
                match child.try_wait() {
                    Ok(Some(_)) => finished = true,
                    Ok(None) => {}
                    Err(e) => {
                        let _ = child.kill();
                        *current = None;
                        let _ = fs::remove_file(&log_path);
                        return Err(AppError::new("TTS_FAILED", format!("等待 Piper 失败：{e}")));
                    }
                }
            } else {
                finished = true;
            }
        }
        if finished {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
    }

    let mut exit_status = None;
    {
        let mut current = runtime
            .current
            .lock()
            .map_err(|_| AppError::new("TTS_STATE", "TTS 状态锁失效"))?;
        if let Some(mut child) = current.take() {
            if cancelled || timed_out {
                let _ = child.kill();
            }
            exit_status = child.wait().ok();
        }
    }

    let log_text = fs::read_to_string(&log_path).unwrap_or_default();
    let _ = fs::remove_file(&log_path);

    if cancelled {
        return Err(AppError::new("TTS_CANCELLED", "朗读已取消"));
    }
    if timed_out {
        return Err(AppError::new("TTS_TIMEOUT", "语音合成超时"));
    }
    let success = exit_status.map(|status| status.success()).unwrap_or(false);
    if !success {
        return Err(AppError::new(
            "TTS_FAILED",
            format!("Piper 合成失败：{}", summarize_log(&log_text)),
        ));
    }
    if !is_wav(output) {
        return Err(AppError::new("TTS_FAILED", "Piper 未生成有效的 WAV 文件"));
    }
    Ok(())
}

/// 取消当前合成（MiMo 请求会在下一个检查点退出；Piper 进程会被直接终止）。
pub fn cancel(runtime: &TtsRuntime) -> CancelResultDto {
    runtime.cancelled.store(true, Ordering::SeqCst);
    let mut cancelled = false;
    if let Ok(mut current) = runtime.current.lock() {
        if let Some(child) = current.as_mut() {
            let _ = child.kill();
            cancelled = true;
        }
    }
    CancelResultDto { cancelled }
}

pub fn cleanup_cache(paths: &AppPaths) {
    let dir = paths.tts_cache_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    let now = SystemTime::now();
    let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("wav") {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let modified = metadata.modified().unwrap_or(now);
        if let Ok(age) = now.duration_since(modified) {
            if age.as_secs() > 7 * 24 * 3600 {
                let _ = fs::remove_file(&path);
                continue;
            }
        }
        files.push((modified, metadata.len(), path));
    }
    let total: u64 = files.iter().map(|(_, len, _)| *len).sum();
    let limit: u64 = 500 * 1024 * 1024;
    if total > limit {
        files.sort_by_key(|(modified, _, _)| *modified);
        let mut removed = 0u64;
        for (_, len, path) in &files {
            if total - removed <= limit {
                break;
            }
            if fs::remove_file(path).is_ok() {
                removed += len;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        clean_speech_text, heuristic_roles, infer_attribution_role, normalize_role,
        parse_role_json, unify_quote_roles,
    };

    #[test]
    fn strips_quotes_and_edge_punctuation_for_tts() {
        assert_eq!(clean_speech_text("“你好，世界。”"), "你好，世界");
        assert_eq!(clean_speech_text("（测试）文本！"), "测试文本");
        assert_eq!(clean_speech_text("……"), "");
        assert_eq!(clean_speech_text("   "), "");
        assert_eq!(clean_speech_text("他说：“走吧。”"), "他说：走吧");
    }

    #[test]
    fn unifies_roles_inside_one_quote_span() {
        let segments = vec![
            "“一箱打折的袋装奶！".to_string(),
            "还有去传达室看看！".to_string(),
            "还玩游戏？".to_string(),
            "有什么用？”".to_string(),
            "婶婶的声音响起。".to_string(),
        ];
        let flags = vec![true, true, true, true, false];
        let mut roles = vec![
            "female".to_string(),
            "narrator".to_string(),
            "male".to_string(),
            "narrator".to_string(),
            "narrator".to_string(),
        ];
        unify_quote_roles(&mut roles, &flags, &segments, "“一箱打折的袋装奶！还有去传达室看看！还玩游戏？有什么用？”婶婶的声音响起。");
        assert_eq!(&roles[0..4], &["female", "female", "female", "female"]);
        assert_eq!(roles[4], "narrator");
    }

    #[test]
    fn narration_is_narrator_and_quotes_get_speaker_gender() {
        let segments = vec![
            "他走进房间。".to_string(),
            "“你来了。”".to_string(),
            "她轻声说。".to_string(),
            "窗外的雨还在下。".to_string(),
        ];
        let flags = vec![false, true, false, false];
        let context = "他走进房间。“你来了。”她轻声说。窗外的雨还在下。";
        let roles = heuristic_roles(&segments, context, &flags);
        assert_eq!(roles[0], "narrator");
        assert_eq!(roles[2], "narrator");
        assert_eq!(roles[3], "narrator");
        // 引号后紧跟“她轻声说”，应判为女声而不是交替猜测。
        assert_eq!(roles[1], "female");
    }

    #[test]
    fn attribution_prefers_pronoun_right_before_speech_verb() {
        let segments = vec!["“快走！”".to_string(), "他低声说道。".to_string()];
        let role = infer_attribution_role(
            "“快走！”他低声说道。",
            &segments,
            0,
            1,
        );
        assert_eq!(role, Some("male"));
    }

    #[test]
    fn role_labels_are_normalized_tolerantly() {
        assert_eq!(normalize_role("narrator"), Some("narrator"));
        assert_eq!(normalize_role("旁白"), Some("narrator"));
        assert_eq!(normalize_role("叙述"), Some("narrator"));
        assert_eq!(normalize_role("女声"), Some("female"));
        assert_eq!(normalize_role("男性"), Some("male"));
        assert_eq!(normalize_role("老奶奶"), Some("elder_female"));
        assert_eq!(normalize_role("儿童"), Some("child"));
        assert_eq!(normalize_role("unknown-role"), None);
    }

    #[test]
    fn role_json_accepts_object_and_chinese_labels() {
        let body = serde_json::json!({
            "choices": [
                { "message": { "content": "[{\"role\":\"旁白\"},\"女声\",\"male\"]" } }
            ]
        })
        .to_string();
        let roles = parse_role_json(&body).expect("应能解析");
        assert_eq!(roles, vec!["narrator", "female", "male"]);

        let plain = serde_json::json!({
            "choices": [{ "message": { "content": "[\"narrator\",\"female\"]" } }]
        })
        .to_string();
        assert_eq!(
            parse_role_json(&plain).unwrap(),
            vec!["narrator", "female"]
        );
    }
}
