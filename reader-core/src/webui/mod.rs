//! 内嵌 WebUI 服务：把 ReaderApp 的浏览器版直接跑在桌面版进程里。
//!
//! - 复用同一个 `reader-core` 全局状态（同一个 SQLite、同一套 TTS）；
//! - 只监听 127.0.0.1（可由桌面版选择 0.0.0.0 供手机/平板访问）；
//! - 每次启动生成随机 32 位令牌注入 `index.html`，`/api/*` 必须带 `X-Reader-Token`；
//! - 静态站点默认取 `<exe 目录>/web/dist`（桌面便携包会带上）。

pub mod http;
pub mod segment;

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// 请求处理共享配置。
pub struct ServerConfig {
    pub token: String,
    pub static_dir: Option<PathBuf>,
}

/// 启动结果：桌面版据此显示地址/打开浏览器。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebUiInfo {
    pub host: String,
    pub port: u16,
    /// 本机浏览器地址（始终是 127.0.0.1）
    pub url: String,
    /// 局域网地址（仅 0.0.0.0 监听时有值）
    pub lan_url: Option<String>,
    /// 访问令牌（只在本机 UI/页面使用）
    pub token: String,
}

struct Handle {
    server: Arc<tiny_http::Server>,
    info: WebUiInfo,
    thread: Option<thread::JoinHandle<()>>,
}

/// WebUI 页面回报的朗读状态（合成进度 / 当前朗读文字），供桌面版对话框实时显示。
static PLAYBACK: OnceLock<Mutex<Option<serde_json::Value>>> = OnceLock::new();

fn playback_slot() -> &'static Mutex<Option<serde_json::Value>> {
    PLAYBACK.get_or_init(|| Mutex::new(None))
}

/// 覆盖最近的朗读状态（`updatedAt` 由服务端补充）。
pub fn set_playback(value: serde_json::Value) {
    let mut guard = playback_slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = Some(value);
}

/// 最近一次朗读状态；无状态时返回 JSON null。
pub fn playback_json() -> serde_json::Value {
    let guard = playback_slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.clone().unwrap_or(serde_json::Value::Null)
}

static WEBUI: OnceLock<Mutex<Option<Handle>>> = OnceLock::new();

fn slot() -> &'static Mutex<Option<Handle>> {
    WEBUI.get_or_init(|| Mutex::new(None))
}

/// 启动内嵌 WebUI（已运行时直接返回现有信息）。
pub fn start(host: &str, port: u16) -> AppResult<WebUiInfo> {
    start_with_static(host, port, resolve_web_dir())
}

/// 启动内嵌 WebUI，并显式指定静态站点目录（测试/调试用）。
pub fn start_with_static(
    host: &str,
    port: u16,
    static_dir: Option<PathBuf>,
) -> AppResult<WebUiInfo> {
    let mut guard = slot().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(handle) = guard.as_ref() {
        if handle.server.server_addr().to_ip().is_some() {
            return Ok(handle.info.clone());
        }
    }

    let ip: IpAddr = host
        .trim()
        .parse()
        .map_err(|_| AppError::new("WEBUI_HOST", format!("监听地址不合法：{host}")))?;
    let server = Arc::new(
        tiny_http::Server::http(SocketAddr::new(ip, port)).map_err(|error| {
            AppError::new(
                "WEBUI_BIND",
                format!("无法监听 {ip}:{port}：{error}（端口可能被占用）"),
            )
        })?,
    );
    let actual_port = server
        .server_addr()
        .to_ip()
        .map(|addr| addr.port())
        .unwrap_or(port);
    let token = generate_token();
    let config = Arc::new(ServerConfig {
        token: token.clone(),
        static_dir,
    });

    let lan_url = if ip.is_loopback() {
        None
    } else {
        local_lan_ip().map(|address| format!("http://{address}:{actual_port}/"))
    };
    let info = WebUiInfo {
        host: ip.to_string(),
        port: actual_port,
        url: format!("http://127.0.0.1:{actual_port}/"),
        lan_url,
        token,
    };

    let server_for_thread = Arc::clone(&server);
    let config_for_thread = Arc::clone(&config);
    let thread = thread::Builder::new()
        .name("reader-webui-accept".to_string())
        .spawn(move || {
            for request in server_for_thread.incoming_requests() {
                let config = Arc::clone(&config_for_thread);
                let spawned = thread::Builder::new()
                    .name("reader-webui-request".to_string())
                    .spawn(move || http::handle_request(request, &config));
                if let Err(error) = spawned {
                    eprintln!("无法创建 WebUI 请求线程：{error}");
                }
            }
        })
        .map_err(|error| AppError::new("WEBUI_THREAD", format!("无法启动 WebUI 线程：{error}")))?;

    *guard = Some(Handle {
        server,
        info: info.clone(),
        thread: Some(thread),
    });
    Ok(info)
}

/// 停止内嵌 WebUI；返回本次是否真的停止了服务。
pub fn stop() -> bool {
    let mut guard = slot().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(mut handle) = guard.take() else {
        return false;
    };
    handle.server.unblock();
    if let Some(thread) = handle.thread.take() {
        let _ = thread.join();
    }
    true
}

/// 当前运行状态。
pub fn status() -> Option<WebUiInfo> {
    let guard = slot().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.as_ref().map(|handle| handle.info.clone())
}

/// 查找静态站点目录。
///
/// 优先级（找到第一个含 `index.html` 的目录）：
/// 1. 环境变量 `READER_WEB_DIR`（显式指定，即使缺 index.html 也原样使用，由请求层返回 503）；
/// 2. `<exe_dir>/web/dist`（打包发布布局）；
/// 3. `<exe_dir>/../../../web/dist`（cargo 构建时的仓库根布局：target/release → 仓库根）；
/// 4. `<exe_dir>/../../../../web/dist`（兜底布局）；
/// 5. `<cwd>/web/dist`（脚本以仓库根为工作目录启动时）。
pub fn resolve_web_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("READER_WEB_DIR") {
        let dir = dir.trim();
        if !dir.is_empty() {
            return Some(PathBuf::from(dir));
        }
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|parent| parent.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let candidates = [
        exe_dir.join("web").join("dist"),
        exe_dir
            .join("..")
            .join("..")
            .join("..")
            .join("web")
            .join("dist"),
        exe_dir
            .join("..")
            .join("..")
            .join("..")
            .join("..")
            .join("web")
            .join("dist"),
        // 开发布局：ReaderApp/bin/x64/Debug/net8.0-windows... → 仓库根
        exe_dir
            .join("..")
            .join("..")
            .join("..")
            .join("..")
            .join("..")
            .join("web")
            .join("dist"),
        exe_dir
            .join("..")
            .join("..")
            .join("..")
            .join("..")
            .join("..")
            .join("..")
            .join("web")
            .join("dist"),
        cwd.join("web").join("dist"),
    ];
    candidates
        .into_iter()
        .find(|dir| dir.join("index.html").is_file())
}

/// 生成 32 位 hex 访问令牌（不引入 rand 依赖）。
fn generate_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let pid = std::process::id() as u64;
    let address = &nanos as *const u64 as u64;
    let mut state = nanos
        ^ pid.rotate_left(17)
        ^ address.rotate_left(31)
        ^ 0x9E37_79B9_7F4A_7C15;
    if state == 0 {
        state = 0x2545_F491_4F6C_DD1D;
    }
    let mut token = String::with_capacity(32);
    for _ in 0..2 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        token.push_str(&format!("{state:016x}"));
    }
    token
}

/// 取本机局域网 IPv4：UDP connect 不实际发包，让系统选出默认网卡地址。
fn local_lan_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    let address = socket.local_addr().ok()?;
    let ip = address.ip();
    if ip.is_loopback() || ip.is_unspecified() {
        None
    } else {
        Some(ip)
    }
}
