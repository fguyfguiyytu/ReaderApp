//! `reader-server`：独立运行 WebUI 服务的可执行文件（开发/无桌面环境时使用）。
//!
//! 桌面版已把同样的服务内嵌进 ReaderApp.exe，这个二进制只是同一份实现的薄封装。
//!
//! 环境变量：
//! - `READER_WEB_PORT`（默认 8757）
//! - `READER_WEB_HOST`（默认 127.0.0.1；手机访问用 0.0.0.0）
//! - `READER_WEB_DIR`（静态站点目录，默认自动查找 `web/dist`）
//! - `READER_APP_DATA`（数据目录，默认 `%LOCALAPPDATA%\ReaderApp`）

use std::env;
use std::thread;
use std::time::Duration;

fn main() {
    let port = env::var("READER_WEB_PORT")
        .ok()
        .and_then(|value| value.trim().parse::<u16>().ok())
        .filter(|port| *port != 0)
        .unwrap_or(8757);
    let host = env::var("READER_WEB_HOST")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "127.0.0.1".to_string());

    match reader_core::webui::start(&host, port) {
        Ok(info) => {
            println!("ReaderApp WebUI: {}", info.url);
            if let Some(lan) = &info.lan_url {
                println!("手机/平板访问: {lan}（需同一局域网）");
                println!(
                    "安全提示: 局域网内其他设备可打开页面；API 仍需随机访问令牌，建议只可信网络使用。"
                );
            }
            println!("静态目录: 自动查找 web/dist（可用 READER_WEB_DIR 覆盖）");
            println!("安全令牌: 已注入 index.html（请求头 X-Reader-Token）");
            loop {
                thread::sleep(Duration::from_secs(3600));
            }
        }
        Err(error) => {
            eprintln!("ReaderApp WebUI 启动失败：[{}] {}", error.code, error.message);
            std::process::exit(1);
        }
    }
}
