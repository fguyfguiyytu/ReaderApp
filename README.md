# 拾页阅读（Shiye Reader）

<p align="center">
  <img src="docs/screenshots/app-icon-preview.png" width="92" alt="拾页阅读图标">
</p>

<p align="center">
  <a href="https://github.com/fguyfguiyytu/ReaderApp/releases/latest"><img src="https://img.shields.io/github/v/release/fguyfguiyytu/ReaderApp?label=release" alt="Release"></a>
  <a href="https://github.com/fguyfguiyytu/ReaderApp/releases"><img src="https://img.shields.io/github/downloads/fguyfguiyytu/ReaderApp/total?label=downloads" alt="Downloads"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D4" alt="Platform">
  <img src="https://img.shields.io/badge/.NET-8-512BD4" alt=".NET 8">
  <img src="https://img.shields.io/badge/Rust-stable-DEA584" alt="Rust">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/fguyfguiyytu/ReaderApp?color=c239b3" alt="MIT License"></a>
</p>

<p align="center">
  <a href="https://github.com/fguyfguiyytu/ReaderApp/releases/latest"><strong>⬇ 下载便携版</strong></a>
  &nbsp;·&nbsp;
  <a href="https://fguyfguiyytu.github.io/ReaderApp/">在线介绍页</a>
  &nbsp;·&nbsp;
  <a href="LICENSE">MIT License</a>
</p>

<p align="center">
  <img src="docs/screenshots/demo.gif" width="880" alt="拾页阅读演示：书架、阅读、逐字跟踪、右键菜单、搜索高亮、目录锚点">
</p>

## 下载

| 版本 | 文件 | 说明 |
| --- | --- | --- |
| **安装版**（推荐） | [`ReaderApp-Setup-x64.exe`](https://github.com/fguyfguiyytu/ReaderApp/releases/latest) | 向导式安装，默认装到 `Program Files`（也支持仅当前用户安装）；自动创建开始菜单与可选桌面快捷方式，可在「应用和功能」中卸载 |
| **便携版** | [`ReaderApp-win-x64.zip`](https://github.com/fguyfguiyytu/ReaderApp/releases/latest) | 解压即用，不写注册表；整个文件夹需保持完整（WinUI 3 依赖原生 DLL 与 XAML 资源） |

两个版本的功能完全相同，用户数据（书籍、进度、书签、设置）都保存在 `%LOCALAPPDATA%\ReaderApp`，可以随时互相替换。

一个 Windows 桌面 EPUB 阅读器：**WinUI 3 (C#) 前端 + Rust cdylib 核心 + 小米 MiMo 云端朗读（Piper 离线备用）**。

- 书架：导入 / 删除 EPUB，显示封面、作者、章节数与最近阅读章节；顶部可按**书名 / 作者**即时筛选（Esc 清空、Enter 打开第一条）。**点击卡片任意位置都能打开**（含封面、文字下方、卡片间距），键盘焦点在卡片上按 Enter/空格也可打开；卡片对读屏软件读出书名。
- 阅读：章节正文、目录跳转（支持**章节内锚点**）、适合中文的长文排版；支持**书内搜索**（全书正文 + 章节标题关键词、点击结果跳转并高亮命中，F3/Shift+F3 在命中间移动，Esc 清除高亮）。
- 排版：**字体 / 字号 / 行距 / 页边距 / 主题（深色、浅色、护眼）** 可调，实时生效并持久化；系统开启高对比度时自动改用系统配色。
- 书签：在当前位置或任意段落添加书签，书签列表可跳转、删除；位置持久化在本地数据库。
- 进度：关闭应用后重新打开，恢复到上次阅读的章节与段落位置；可开启「跟读」让朗读进度自动成为阅读进度。
- 朗读：默认使用**小米 MiMo-TTS**（在线，音色自然），支持「朗读本页 / 朗读本章」、暂停/继续/停止、中文音色选择、语速调节；可在「朗读设置」中切换为 **Piper 离线** 通道。开启「连续朗读」后，本章播放时会在后台**预合成下一章**，播完自动接续，切换几乎无等待。开启「文字跟踪」后，当前正在朗读的**句子会高亮并自动滚动**到可视区域；再开「逐字」会在句内按音频进度**逐字推进高亮**。开启「多音色」后，由 MiMo 文本模型或第三方 OpenAI 兼容 API 自动判断旁白/男/女对话并切换音色。
- 右键菜单：在正文任意段落上右键可**从这里开始朗读**、在本段添加书签、复制本段。
- 键盘：Ctrl+F 搜索、F3 / Shift+F3 命中导航、空格暂停/继续、←/→ 与 PageUp/PageDown 翻页、Esc 关闭面板或清除高亮。
- 数据本地保存：书籍、章节、封面、阅读进度、书签、排版设置都在本机；**API Key 用 Windows DPAPI 加密后存库**（绑定当前用户，换机需重填）；只有使用 MiMo 朗读时才会把**待朗读文本**发送到 `api.xiaomimimo.com`。
- 浏览器版：HTTP 服务内嵌在桌面版进程中（Vue 3 + WinUI on Web 前端，复用同一 `reader-core`），书架点「浏览器版」即可在浏览器使用，功能与桌面版对齐、数据互通（见上文「浏览器版 WebUI」）。

## 界面截图

| 书架 | 阅读与进度恢复 |
| --- | --- |
| ![书架](docs/screenshots/01-library.png) | ![阅读与进度恢复](docs/screenshots/02-reader-restored.png) |

| 小米 MiMo 通道（本地 mock 联调） | 朗读设置 |
| --- | --- |
| ![MiMo 通道](docs/screenshots/03-mimo-channel.png) | ![朗读设置](docs/screenshots/04-tts-settings.png) |

| 文字跟踪（当前句高亮） | 逐字跟踪（句内推进） |
| --- | --- |
| ![文字跟踪](docs/screenshots/07-text-tracking.png) | ![逐字跟踪](docs/screenshots/18-word-tracking.png) |

| 排版设置 | 浅色主题 |
| --- | --- |
| ![排版设置](docs/screenshots/14-typography-dialog.png) | ![浅色主题](docs/screenshots/15-light-theme.png) |

| 目录（含章节内锚点） | 书签列表 |
| --- | --- |
| ![目录锚点](docs/screenshots/16-toc-anchors.png) | ![书签](docs/screenshots/17-bookmarks.png) |

| 右键：从这里开始朗读 | 搜索命中高亮 |
| --- | --- |
| ![右键菜单](docs/screenshots/19-context-menu.png) | ![搜索高亮](docs/screenshots/20-search-highlight.png) |

| 朗读本页自动翻页 |
| --- |
| ![自动翻页](docs/screenshots/08-page-advance.png) |

| 真实 MiMo：第一句播放时预合成下一章 |
| --- |
| ![MiMo 预合成](docs/screenshots/09-mimo-prefetch.png) |

应用图标：

![应用图标](docs/screenshots/app-icon-preview.png)

| 便携版（图标已生效） |
| --- |
| ![便携版](docs/screenshots/06-portable-app.png) |

## 浏览器版 WebUI（应用内启动，无需脚本）

除了 WinUI 3 桌面版，本仓库还提供一个**浏览器版**：Vue 3 + [WinUI on Web](https://github.com/Furry-Xiyi/WinUIonWeb)（WinUI 风格控件库）做前端，
本地 HTTP 服务**直接跑在 ReaderApp 进程里**（复用同一个 `reader-core`、同一个数据库），
**功能与桌面版对齐、数据互通**。启动入口就是桌面版书架右上角的「浏览器版」按钮：

| 应用内入口与启动对话框 | 运行中：打开浏览器 / 停止服务 |
| --- | --- |
| ![应用内启动](docs/screenshots/22-webui-start-dialog.png) | ![运行中](docs/screenshots/24-webui-running-dialog.png) |

| 浏览器书架 | 浏览器朗读 + 文字跟踪 |
| --- | --- |
| ![Web 书架](docs/web-screenshots/e2e-01-library.png) | ![Web 朗读](docs/web-screenshots/e2e-03-tts-tracking.png) |

| 书内搜索命中高亮 | 排版设置 |
| --- | --- |
| ![Web 搜索](docs/web-screenshots/e2e-07-search-highlight.png) | ![Web 排版](docs/web-screenshots/e2e-09-typography.png) |

| 目录（含锚点） | 右键：从这里开始朗读 |
| --- | --- |
| ![Web 目录](docs/web-screenshots/e2e-10-toc.png) | ![Web 右键](docs/web-screenshots/e2e-12-context-menu.png) |

| 真实 MiMo 通道播放（浏览器） |
| --- |
| ![Web MiMo](docs/web-screenshots/mimo-02-playing.png) |

移动端（手机浏览器直接访问同一地址，PWA 可添加到主屏幕）：

| 手机书架（两列） | 手机阅读（☰ 菜单 / 折叠朗读栏） |
| --- | --- |
| ![移动书架](docs/web-screenshots/mobile-01-library.png) | ![移动阅读](docs/web-screenshots/mobile-02-reader.png) |

| 手机菜单 | 长按段落菜单 |
| --- | --- |
| ![移动菜单](docs/web-screenshots/mobile-03-menu.png) | ![长按菜单](docs/web-screenshots/mobile-07-longpress.png) |

| 手机朗读（文字跟踪） | 手机横屏 |
| --- | --- |
| ![移动朗读](docs/web-screenshots/mobile-06-playing.png) | ![移动横屏](docs/web-screenshots/mobile-08-landscape.png) |

### 使用方式（推荐：桌面版内启动）

1. 打开「拾页阅读」桌面版；
2. 点书架右上角 **「浏览器版」** → 直接点「启动并打开浏览器」；
   服务在 ReaderApp 进程内启动，**不需要脚本、不需要额外 exe、不会弹服务控制台窗口**；
3. 之后可随时再点「浏览器版」：对话框里可 **打开浏览器** 或 **停止服务**；关闭桌面版会一并停止；
4. 手机/平板访问：启动时勾选「允许手机/平板访问」，启动后对话框会显示 `http://<本机IP>:8757/`，
   手机连同一 Wi‑Fi 打开即可（首次运行 Windows 防火墙询问时选「专用网络」）。

> 端口默认 8757；如果被占用，应用会提示启动失败，可先关闭占用端口的程序。
>
> 独立服务 `reader-server.exe` 与 `scripts\run-web.ps1` 仍保留，供开发/无桌面环境使用，
> **日常使用不需要它们**。

开发时构建前端：

```powershell
npm --prefix web run build          # 桌面版发布脚本会自动把 web/dist 打进 ReaderApp-win-x64
powershell -ExecutionPolicy Bypass -File scripts\publish.ps1
```

### 功能对照

- 书架：导入/删除/搜索、封面、章节数与阅读进度；
- 阅读：目录（章节内锚点）、上一章/下一章、进度自动保存与恢复；
- 搜索：正文 + 章节标题、跳转高亮、F3 / Shift+F3 命中导航、Esc 清除；
- 书签：添加/列表/跳转/删除；
- 排版：字体/字号/行距/页边距/主题（深色/浅色/护眼），实时预览；
- 朗读：MiMo / Piper、音色、语速（浏览器 playbackRate）、朗读本页/本章、暂停/继续/停止、
  连续朗读（本页读完自动翻页、章末自动下一章）、下一章预取；
- 文字跟踪：当前句高亮 + 自动滚动（CSS Custom Highlight API），逐字跟踪、跟读模式；
- 多音色：服务端调用 MiMo 或第三方 OpenAI 兼容 API 判断旁白/男/女；
- 右键段落：从这里开始朗读 / 在本段添加书签 / 复制本段；
- 键盘：Ctrl+F、F3 / Shift+F3、空格暂停、←/→、PageUp/PageDown、Esc。

### 移动端适配

- 响应式：`≤760px` 或手机横屏（高度 ≤540px）自动切换移动布局——书架两列、右上角 ☰ 菜单、
  朗读栏折叠（音色/语速/跟踪选项收进「更多」）、目录/对话框自适应宽度；
- 触屏：段落**长按 500ms** 弹出「从这里开始朗读 / 添加书签 / 复制本段」，按钮点击区域 ≥36px，
  手势滚动，页边距用 `clamp()` 自动收窄；
- 安全区：`viewport-fit=cover` + `env(safe-area-inset-*)`，`100dvh` 适配移动地址栏；
- PWA：`manifest.webmanifest` + 192/512/maskable 图标，可「添加到主屏幕」独立窗口打开；
- 首次触摸静音解锁 Audio，缓解移动浏览器异步播放被拦截（iOS 若仍拦截会提示再次点按）。

**在手机上打开**：桌面版点「浏览器版」时勾选「允许手机/平板访问」，启动后对话框显示
`http://<本机IP>:8757/`，手机与电脑同一 Wi‑Fi 即可访问；首次运行 Windows 防火墙询问时选「专用网络」。
不勾选则只允许本机浏览器访问（仅监听 127.0.0.1）。

> 已实测：应用内启动后 `127.0.0.1:8757` 返回首页 200；勾选局域网后监听 `0.0.0.0:8757` 且局域网地址可访问；
> 点「停止服务」后端口关闭；全程**没有**额外 `reader-server` 进程。

### 锁屏 / 通知栏显示正在朗读的文字（Media Session）

浏览器里不能创建原生 Android `MediaSessionCompat`，但**网页有对应的 Web Media Session API**，
效果等价于“把歌词写进系统媒体元数据”：

- **iOS**：锁屏 / 控制中心的“正在播放”卡片会把 `title` 当歌名显示——这里把
  **当前正在朗读的句子**写进 `title`（`artist` = 章节名，`album` = 书名），即“改歌名当歌词”；
  同时更新 `document.title`（`▶ 当前句`），兼容不上报 Media Session 的旧版 Safari；
- **Android Chrome / Edge**：通知栏与锁屏媒体控件读取同一份 `MediaMetadata`（title/artist/album/artwork），
  显示当前句与书名，并支持 **播放/暂停/停止/上一章/下一章/前后跳一段**（映射到朗读引擎）；
- 每次句子切换更新元数据（Heartbeat 同步 `playbackState` 与 `setPositionState` 进度条）；
  停止/离开页面时 `playbackState='none'`、恢复网页标题。

> 说明：原生 MIUI/ColorOS 的“锁屏歌词”是解析厂商私有字段，**网页拿不到这些私有 key**；
> Web 方案能保证系统媒体卡片（iOS 控制中心、Android 通知栏）显示当前句 + 书名，这已是浏览器能达到的上限。
> 若要真正的原生级锁屏歌词 + 前台服务保活，需要做一层 Android/iOS WebView 原生壳（本轮未做）。

### 朗读连续性（“读着读着停一会”的优化）

- **已修复的根因（2026-12）**：为无缝衔接引入的“预加载下一块”音频元素缺少 `ended` 事件，
  导致第 2 块播完后没有继续安排下一块；合成端又因为“缓冲还有很多”进入等待，
  于是表现为**进度停在 `6/228 (2%)`、状态一直“正在朗读”但声音不动**。已给预加载元素补上
  `ended/error` 处理，长章节实测播放块持续前进（index 0→4、合成 0→12、无缓冲停顿）；
- **移动端缓冲加大**：MiMo 目标缓冲 **35 秒**、Piper **20 秒**（桌面保持 20 秒 / 8 秒），
  减少“合成速度暂时落后 → 读到一半缓冲用尽”的停顿；
- **合成吞吐提高**：服务端 MiMo 并发 3 → **6**，前端每批合成 6 块；播放中保持“目标缓冲 + 20 秒”的前瞻；
- **合成请求加超时**（120 秒）：网络卡死会超时并自动重试，不会无限等待；
- **下一块预加载**：提前把下一段音频放进第二个 `<audio>`（实测 `readyState=4`），
  块与块切换时直接播放，减少每段之间的空档；
- **合成失败自动重试**：网络抖动/限速时对同一批合成重试 2 次（退避 0.7s/1.4s），不再一次失败就整章中断；
- **缓冲状态可见**：真的跟不上时状态栏与桌面版对话框都会显示「缓冲中：已合成 x/y，等待下一段…」，
  合成完成后自动继续；合成停滞超过 20 秒会提示“合成较慢，可能被限速”；
- **锁屏保活限制**：网页锁屏后浏览器可能冻结页面 JS（iOS 尤其明显），单块播完后可能无法自动衔接下一块。
  建议用手机系统浏览器/Edge/Chrome 打开；需要长时间锁屏连续朗读时，更稳妥的是保持屏幕常亮或使用桌面版。

### 安全

- 默认只监听 `127.0.0.1`，不对外网开放；选择「允许手机/平板访问」时才监听 `0.0.0.0`（仅可信局域网）；
- 每次启动生成随机 32 位令牌并注入 `index.html`，所有 `/api/*` 必须带 `X-Reader-Token`，第三方站点无法直接调用；
- API Key 仍以 **Windows DPAPI** 加密保存在本机数据库，页面只显示「已配置」。

### 许可证

`winuionweb` 采用 **GPL-3.0-only**，因此 `web/` 目录（使用该库的前端）按 GPL-3.0 兼容方式分发；
桌面版其余代码仍为 MIT。详见 [`web/README.md`](web/README.md)。

## 架构

```text
┌──────────────────────────────────┐
│  WinUI 3 (C#)                    │  Views / ViewModels / Services
│  LibraryPage / ReaderPage        │
│  ReaderNative（JSON 封装）        │
└───────────────┬──────────────────┘
                │ P/Invoke（C ABI，UTF-8 JSON）
┌───────────────▼──────────────────┐
│  Rust core (reader_core.dll)     │
│  EPUB 解析 / SQLite 进度          │
│  TTS 调度：MiMo HTTP / Piper 子进程│
└───────┬──────────────────┬───────┘
        │ HTTPS            │ 子进程
┌───────▼────────┐  ┌──────▼────────────┐
│ 小米 MiMo-TTS   │  │ piper.exe + 中文模型│
│ api.xiaomimimo  │  │（离线备用）        │
└────────────────┘  └───────────────────┘
```

跨边界约定：

- 所有结构化数据用 **UTF-8 JSON** 传递，信封为 `{"ok":true,"data":...}` 或 `{"ok":false,"code":"...","error":"中文消息"}`。
- Rust 返回的字符串由 `CString::into_raw` 分配，C# 用 `Marshal.PtrToStringUTF8` 读取后必须调用 `native_free_string`；**禁止** `Marshal.FreeHGlobal`。
- 所有导出函数用 `catch_unwind` 包裹，panic 不会穿越 FFI。
- C# 的 `Services/ReaderNative.cs` 统一在 `finally` 中释放指针，业务代码不接触裸指针。
- MiMo API Key 只在 Rust 内使用：`native_get_tts_config` 只返回 `mimoApiKeySet` 布尔值，**绝不把 Key 回传给前端**。

## 目录结构

```text
ReaderApp/
├─ reader-core/                 Rust 核心（cdylib + 调试 CLI）
│  ├─ src/
│  │  ├─ ffi.rs                 C ABI 导出（内存所有权注释）
│  │  ├─ db.rs                  SQLite（系统 winsqlite3，无需编译 SQLite）
│  │  ├─ epub_import.rs         元数据/章节/封面导入
│  │  ├─ epub_struct.rs         OPF/NCX 解析与 TOC→spine 映射
│  │  ├─ tts.rs                 MiMo HTTP TTS + Piper 备用 + 缓存/取消
│  │  ├─ models.rs              JSON DTO（camelCase）
│  │  └─ bin/reader-cli.rs      无 UI 验证工具
│  └─ tests/                    单元测试
├─ ReaderApp/                   WinUI 3 应用
│  ├─ NativeMethods.cs          P/Invoke 声明
│  ├─ Services/                 ReaderNative / TtsService / TextChunker …
│  ├─ ViewModels/               LibraryViewModel / ReaderViewModel
│  └─ Views/                    LibraryPage / ReaderPage（含朗读设置对话框）
├─ scripts/
│  ├─ set-mimo-key.ps1          写入用户级 MIMO_API_KEY 环境变量（可选）
│  ├─ setup-piper.ps1           安装 Piper 运行时与中文语音（离线备用，可选）
│  ├─ build.ps1                 编译 Rust + C#
│  ├─ run.ps1                   启动应用
│  ├─ verify.ps1                端到端验证（导入/章节/进度/语音）
│  └─ make-test-epub.py         生成中文示例书
└─ samples/sample.epub          三章中文示例书（含封面）
```

## 环境要求

- Windows 10 1809+ / Windows 11（x64）
- [.NET 8 SDK](https://dotnet.microsoft.com/download)（本项目用 8.0.422 验证）
- [Rust stable MSVC](https://rustup.rs/)（本项目用 1.100.1 验证）
- Windows App Runtime 1.8
- **小米 MiMo API Key**（默认朗读通道）：在 [MiMo 控制台](https://platform.xiaomimimo.com/console/api-keys) 获取
- 可选：Piper 运行时与中文语音（离线备用，约 85 MB）

> 说明：验证机没有安装 MSVC C++ 工作负载，Rust 使用工具链自带的 `rust-lld` 链接；`rusqlite` 使用系统 `winsqlite3.dll`。`ureq` 使用 Windows 系统 TLS（Schannel），不需要 OpenSSL。

## 快速开始

### 1. 配置 MiMo API Key

推荐写入用户环境变量（**新开的终端 / 应用**才会读到）：

```powershell
# 方式 A：交互式设置（推荐）
powershell -ExecutionPolicy Bypass -File scripts\set-mimo-key.ps1

# 方式 B：直接设置
[Environment]::SetEnvironmentVariable('MIMO_API_KEY', '你的 Key', 'User')
```

也可以不设环境变量，启动应用后打开阅读页右上角「朗读设置」，把 Key 填进去。应用内的 Key 会用 **DPAPI 加密后**保存在本机 `%LOCALAPPDATA%\ReaderApp\reader.db`（详见下文「API Key 的本地加密存储」）。**环境变量优先于本机设置。**

> 如果设置环境变量后应用仍提示“未配置”，请注销/重新登录 Windows，或直接在应用内「朗读设置」填写（部分系统不会立即把新的用户环境变量传给已运行的资源管理器）。

### 2. （可选）安装 Piper 离线备用

```powershell
powershell -ExecutionPolicy Bypass -File scripts\setup-piper.ps1
```

### 3. 构建与启动

```powershell
cd D:\新项目\ReaderApp

powershell -ExecutionPolicy Bypass -File scripts\build.ps1
powershell -ExecutionPolicy Bypass -File scripts\run.ps1
```

首次启动后点击右上角「导入 EPUB」，选择 `samples\sample.epub` 即可体验阅读与朗读。

### 发布便携版（自带运行时）

```powershell
powershell -ExecutionPolicy Bypass -File scripts\publish.ps1
```

输出：

```text
dist\ReaderApp-win-x64\ReaderApp.exe     ← 双击运行（书架点「浏览器版」即可开 WebUI）
```

默认只更新文件夹、**不生成 zip**；确实需要压缩包时用 `scripts\publish.ps1 -Zip`。

便携版使用 **self-contained .NET 8 + Windows App SDK 自包含**，并随包携带 VC++ 运行库，目标机无需安装 .NET 运行时或 Windows App Runtime。由于 WinUI 3 依赖原生 DLL / XAML 资源，目前**不支持压缩成单文件 exe**，整个 `ReaderApp-win-x64` 文件夹需要一起拷贝。

### 桌面快捷方式

```powershell
powershell -ExecutionPolicy Bypass -File scripts\create-desktop-shortcut.ps1
```

会在当前用户桌面创建 `拾页阅读.lnk`，目标为 `dist\ReaderApp-win-x64\ReaderApp.exe`，工作目录与图标均指向该便携版。移动文件夹后重新运行一次脚本即可更新。

### 应用图标

图标由 `scripts\make-app-icon.py` 从指定 PNG 生成多尺寸 `.ico`（16–256 px，圆角外背景透明）：

```powershell
python scripts\make-app-icon.py "C:\路径\icon.png" "ReaderApp\Assets\AppIcon.ico"
```

- `.ico` 通过 csproj 的 `ApplicationIcon` 嵌入 exe，并作为内容复制到输出/发布目录；
- 窗口标题栏运行时通过 `AppWindow.SetIcon` 使用同一图标；
- 预览图：[docs/screenshots/app-icon-preview.png](docs/screenshots/app-icon-preview.png)。

## 使用说明

### 朗读设置

阅读页右上角「朗读设置」：

| 字段 | 说明 |
| --- | --- |
| 朗读通道 | 小米 MiMo（在线，默认）/ Piper（离线备用） |
| MiMo API Key | 留空表示保持现有 Key / 使用环境变量；填入可覆盖本机保存值 |
| MiMo 接口地址 | 默认 `https://api.xiaomimimo.com/v1` |
| MiMo 模型 | 默认 `mimo-v2.5-tts` |
| 音色 | 中文：冰糖、茉莉、苏打、白桦；英文：Mia、Chloe、Milo、Dean |
| 多音色 | 仅 MiMo；用 MiMo 文本模型逐句判断旁白/男/女/儿童/老人，自动切换音色（旁白=当前音色，男=白桦，女=冰糖） |

### 多音色（AI 分角色）

在「朗读设置」中勾选「多音色」后：

- 每章开始朗读前，优先调用**「朗读设置」里配置的第三方角色分析 API**；未配置时使用 MiMo 文本模型（默认 `mimo-v2.6-flash`），把每句分类为 `narrator / male / female / child / elder_male / elder_female`；
- 发送给 AI 的不只是孤立句子，而是**完整段落/章节上下文 + 每句是否处于对话引号内的标记**；即使引号内的对话被标点切成多个片段、说话人写在引号之后（如“……有什么用？”婶婶的声音响起），也会把整段对话判给“婶婶”（女声）；
- **只有真正的对话引号才换声**：行文里的引用词/术语/书名（如 “GG”、“Good Game”、《小说绘》）按旁白读，不会因为出现引号就切换音色；
- **同一段引号对话强制使用同一个角色/音色**，不会逐句在男声/女声/旁白之间跳；引号后的“婶婶的声音……”等叙述仍由旁白朗读；
- 旁白使用当前音色，男性/老人使用 **白桦**，女性/儿童使用 **冰糖**；同一句音频独立合成，播放时无缝拼接；
- 文字跟踪、连续朗读、自动翻页继续生效；
- AI 分析失败时自动回退到规则判断（引号状态 + 上下文里的 她/他/婶婶/叔叔 等线索），不会阻塞朗读；
- **会产生额外的文本模型调用**（每章一次左右）；不需要时关闭勾选即可；
- 多音色模式下暂不做「下一章预合成」（因为每个角色音色不同，预合成会产生错误缓存），但连续朗读仍会自动进入下一章。

#### 使用第三方 API 做角色分类

在「朗读设置」的「第三方角色分析 API」中填写：

| 字段 | 说明 |
| --- | --- |
| Base URL | 例如 `https://api.openai.com/v1`、`https://api.deepseek.com/v1` 或你的代理地址；也接受完整 `/chat/completions` 地址 |
| API Key | 第三方 Key（本机保存；也可用环境变量 `ROLE_API_KEY`） |
| Model | 例如 `gpt-4o-mini`、`deepseek-chat` 等 |

要求：接口兼容 OpenAI Chat Completions：

```http
POST {BaseUrl}/chat/completions
Authorization: Bearer {API Key}
Content-Type: application/json
```

返回 `choices[0].message.content` 为角色 JSON 数组（如 `["narrator","female","male"]`），数量与发送句子数一致。

优先级：**第三方 API > MiMo 文本模型 > 规则判断**。也可用环境变量：`ROLE_API_BASE_URL`、`ROLE_API_KEY`、`ROLE_API_MODEL`。

#### 旁白识别准确率优化（2026-12）

多音色/角色分析里最容易出错的是“把旁白当成对白”。本轮专门提高了旁白识别准确率（桌面版与浏览器版共用逻辑）：

- **漏写闭引号不再吞掉整章**：引号配对按**段落**结算——某段只有开引号时，只把该段当对话，
  不会像以前那样“延续到文本末尾”，导致后面几段、甚至整章旁白都被判成对白；
- **对话判定更严格**：以前“引号内容 ≥12 字”就算对话，`所谓“内卷式竞争”，……` 这类长引用会被误判；
  现在必须满足其一：引号内含句末标点 / 引号后有“说、道、声音”等提示 / 引号前是冒号 /
  独占段首且以句末标点结尾；
- **片段按覆盖率判定**：一个片段至少 **50% 字符**落在对话引号内才算对白。
  `他念了一句“阿弥陀佛”就转身走了。` 这种旁白为主、夹短引用的句子仍然用旁白音色；
- **说话人性别更准**：优先看离对白最近的提示语（`她低声说`、`他问道`、`母亲的声音`）里动词前的代词，
  而不是“附近出现过他/她”就下结论；仍无法判断时才交替男女；
- **AI 提示词重写**：明确“旁白优先”，`inQuote=false` 一律旁白；只给首尾片段附近约 1.6k 字上下文
  （避免整章过长被截断/注意力稀释），temperature=0，并附 few-shot 示例；
- **解析更宽容**：AI 返回 `{"role":"male"}`、`["narrator","女声","男"]` 等都能识别，
  并兼容“旁白/叙述/男声/女声/老人”等中文标签，减少因格式差异整体回退到规则判断；
- 桌面版 C# 的 `FindQuoteSpans / IsDialogueSpan / ComputeQuoteFlags / HeuristicRoles`
  已同步同样的修复；浏览器版服务端使用 Rust 同名实现。

验证：`cargo test --lib` **20/20 通过**，新增用例覆盖“漏闭引号跨段不吞旁白”、
“长引用仍为旁白”、“旁白夹短引用仍为旁白”、“提示语性别识别”、“角色标签容错解析”等。

### 桌面版对话框实时显示 Web 朗读状态

浏览器版朗读时，桌面版「浏览器版」→「浏览器版运行中」对话框会实时显示（每 0.7 秒刷新）：

- 书名 · 章节名；
- **合成进度**：`合成进度：3/4（75%）` + 进度条；
- **正在朗读的文字**：当前句（`正在朗读：夜色像一层薄薄的墨……`），暂停时显示 `已暂停在：…`；
- 状态：正在朗读 / 已暂停 / 等待点「▶ 点击播放」/ 已停止 / 朗读出错原因；
- 浏览器页面关闭或切走后超过 15 秒，会显示“页面已停止更新”，避免看到过期状态。

实现：Web 页面通过 `POST /api/webui/status` 把状态回报给本地服务（2.5 秒心跳），
桌面版调用 FFI `native_webui_playback_status` 轮询显示；数据只在本机内存，不落库、不出网。

| 实时状态对话框 |
| --- |
| ![实时状态](docs/screenshots/25-webui-live-status.png) |

### 朗读不连续/中间停顿的修复

旧版本是「合成一句→入队→播放」，当下一句还没合成完时会出现空档。现在默认是**边合成边播 + 合成块合并**：

- **合成块合并**：把同一音色的相邻短句合并成一段文本（≤180 字 / ≤4 句）再请求 TTS。
  MiMo 单次请求有 3–4 秒固定开销（与字数关系不大），逐句请求时吞吐只比实时略快，
  网络一抖动缓存就枯竭；合并后请求数降到约 1/3，同样时间内合成出的音频多 2–3 倍；
- 先攒约 **20 秒音频缓冲**再开始播放（Piper 8 秒），之后并行合成继续补缓冲；
- MiMo 通道最多 **3 路并行** HTTP 合成，并允许「当前章合成」与「下一章预合成」并行；
- 长章节（例如上千句）不会等整章合成完才播；「完整预合成」只在短页/短章（≤40 句）时生效；
- 合成阶段「暂停」按钮不可用，避免误触；音频真正开始后才可以暂停；
- Piper 是本地 CPU 合成，仍保持串行。

实测（MiMo，边合成边播，34 个块）：

```text
合成请求 22 次，共产出 435 秒音频
播放墙钟 79.0 秒 / 媒体时间 79.1 秒 → 比例 1.00，期间 0 次卡顿
```

同一测试里单次 MiMo 请求平均 8.8 秒（网络偏慢），合并块后依然稳定跟得上。
块内各句的起止时间按字数比例插值，因此「文字跟踪/逐字」仍然逐句推进。

如果仍遇到明显停顿，通常是网络/单次合成延迟超过缓冲，可反馈具体书籍/章节，我再加大缓冲或合并更多句子。

### 崩溃诊断（闪退排查）

应用现在会把异常与运行会话记录到本地，便于定位闪退：

| 文件 | 内容 |
| --- | --- |
| `%LOCALAPPDATA%\ReaderApp\crash.log` | 未处理异常（XAML / AppDomain / 未观察的 Task 异常）完整堆栈 |
| `%LOCALAPPDATA%\ReaderApp\session.log` | 每次启动写 `start`、正常关闭写 `exit`；若上次没有 `exit`，下次启动会记录 `previous session ended abnormally` |
| `%TEMP%\reader-tts.log` | 设置环境变量 `READER_DEBUG_TTS=1` 后记录合成/播放时间线（每次请求耗时、缓冲、播放位置） |
| `%TEMP%\reader-scroll.log` | 设置环境变量 `READER_DEBUG_SCROLL=1` 后记录文字跟踪的滚动决策 |

同时做了崩溃防护：

- 播放器原生回调（`MediaEnded` / `MediaFailed` / `PlaybackStateChanged` / 列表项切换 / 跟踪定时器）全部先判断是否已释放，并吞掉回调内异常——关闭窗口时不会再因为「回调访问已销毁的 MediaPlayer」而崩溃；
- `Dispose` 先解绑原生事件，再停止、最后释放播放器，每步都单独 try/catch；
- 关闭窗口的清理逻辑任一步抛异常都只记录日志，不向外抛。

### 暂停 / 继续

- 播放开始后「暂停」可用；点一下暂停，按钮变为「继续朗读」，状态栏显示 **已暂停**；
- 暂停期间**不会再自动恢复播放**：长章节是边合成边播，后台合成还会继续往播放列表里补音频块，旧实现会在补块时顺手调用 `Play()`，导致“暂停后停一会又自己播”；
  现在 TtsService 记录用户是否主动暂停（`_userPaused`），补块/缓冲补位时都不会重新启动播放，只有点「继续朗读」才恢复；
- 暂停时逐字高亮的计时也会暂停，继续后从原位置接上；
- 暂停时状态栏不会被后台合成进度覆盖（仍显示「已暂停」）；
- 点「继续朗读」后从 MediaPlayer 的原位置继续，不重新合成；按钮与状态栏立即切回「朗读中…」
  （内部用“用户暂停”标记判断，而不依赖 MediaPlayer 异步切换的播放状态）。

| 暂停状态（状态栏「已暂停」，按钮变为「继续朗读」） |
| --- |
| ![暂停](docs/screenshots/21-paused.png) |

### 停止后从原位置继续

- 点「停止」时记录当前朗读到的句子位置；
- 再次点「朗读本章」会显示「从上次停止位置继续…」，从该句继续读，而不是从章首重读；
- 点「暂停」再点「继续」则保持 MediaPlayer 的位置，不受影响；
- 切换章节、自然读完本章后，会清除停止位置。

- 切换通道后，请先保存并重新打开「朗读设置」，音色列表才会刷新为对应通道的音色。
- MiMo 限速 **100 RPM**（每分钟请求数）。应用按 ≤220 字分块顺序合成，正常阅读不会触发限速；触发 429 时会自动退避重试。
- 「语速」滑块：**统一由播放器倍率实现**（0.6×–1.8×，实时生效），不会再出现“调了没反应”；合成始终按中性语速进行，切换语速不需要重新合成。

### 搜索

#### 书架搜索

- 书架右上角搜索框，按书名或作者即时过滤；
- 无匹配时显示「没有找到匹配的书籍」，清空后恢复全部；
- 键盘：**Esc 清空**搜索框，**Enter 打开第一条结果**。

#### 书内搜索

- 阅读页顶部「搜索」（或 Ctrl+F）→ 输入关键词（防抖 250 ms）→ 全书搜索；
- 同时匹配**章节标题**与正文：标题命中标记为「标题命中」，正文命中显示章节 + 前后文片段；最多 50 条；
- 点击结果或按 Enter：自动跳到对应章节、滚动到命中位置，并用蓝色高亮标出关键词；
- 跳转后在阅读页按 **F3 / Shift+F3** 在命中之间前后移动（状态栏显示「命中 3/50」）；
- **Esc** 清除搜索高亮；
- 实现：Rust `search_book` 在 `chapters` 表上逐章扫描（大小写不敏感），返回的 `charOffset` 与阅读页段落偏移坐标系完全一致（段落间双换行）。

| 书架搜索 | 书内搜索 |
| --- | --- |
| ![书架搜索](docs/screenshots/10-library-search.png) | ![书内搜索](docs/screenshots/11-inbook-search.png) |

| 点击结果跳转并高亮 | 语速滑块 |
| --- | --- |
| ![搜索跳转](docs/screenshots/12-search-jump.png) | ![语速](docs/screenshots/13-speed-slider.png) |

### 排版设置与主题

阅读页顶部「排版」：

- 可调 **字体**（雅黑 / 宋体 / 黑体 / 楷体 / Segoe UI）、**字号**（14–32）、**行距**（1.3–2.4 倍）、**页边距**（0–160 px）；
- **主题**：深色 / 浅色 / 护眼（米黄）；
- 所有调整在对话框里**实时预览**，点「保存」写入本地数据库并持久化；
- 系统开启**高对比度**时，正文与高亮交给系统配色，避免自定义颜色破坏可读性；
- 实现：`reader.settings` 存于 `settings` 表，Rust 侧解析/夹取越界值。

| 排版设置 | 浅色主题 |
| --- | --- |
| ![排版设置](docs/screenshots/14-typography-dialog.png) | ![浅色主题](docs/screenshots/15-light-theme.png) |

### 书签

- 顶部「书签」→ 列表（章节、位置、备注、时间）+「添加当前位置」；
- 也能在正文右键「在本段添加书签」；
- 点书签跳转，右侧「删除」移除；
- 同一位置重复添加会更新备注，不会产生重复书签；
- 存储：`bookmarks(book_id, chapter_index, char_offset, note)`，随书籍删除级联清理。

### 跟读 / 逐字跟踪

- **跟读**（默认关闭）：开启后朗读时把阅读进度同步到当前朗读的句子（约每 2 秒保存一次），停止时固定在最后朗读位置；关闭时保持“朗读与阅读进度解耦”。
- **逐字**（默认关闭，需「文字跟踪」开启）：TtsService 按「播放位置 / 合成块时长」换算出句内进度并持续推送，UI 只高亮到当前进度，形成卡拉 OK 式跟踪；暂停时高亮同步暂停。

### 目录与章节内锚点

- 导入时解析 NCX / EPUB3 nav 中带 `#fragment` 的目录项，读取锚点元素内部文本并在章节正文中定位，换算成阅读页字符偏移；
- 目录列表在章节下缩进显示这些锚点；点击可**直接定位到章节内部**（没有锚点的书仍跳章节开头）；
- 已有书籍不受影响：只有新导入且目录带锚点的书才会出现锚点子项。

### 正文右键菜单

在任意段落上右键：

- **从这里开始朗读**：从该段开始朗读（含后续段落），跳过前面内容；
- **在本段添加书签**；
- **复制本段**。

| 右键菜单 | 搜索命中高亮 |
| --- | --- |
| ![右键菜单](docs/screenshots/19-context-menu.png) | ![搜索高亮](docs/screenshots/20-search-highlight.png) |

### 键盘快捷键

| 按键 | 作用 |
| --- | --- |
| Ctrl+F | 打开书内搜索 |
| F3 / Shift+F3 | 下一个 / 上一个搜索命中 |
| 空格 | 暂停 / 继续朗读 |
| ← / → | 向后 / 向前翻一页 |
| PageUp / PageDown | 翻页 |
| Esc | 关闭目录面板；再按清除搜索高亮 |
| 书架搜索框 Esc / Enter | 清空搜索 / 打开第一条结果 |

### 连续朗读与「预合成下一章」

阅读页顶部的「连续朗读」勾选项（默认开启）同时控制两件事：

1. **后台预合成**：用「朗读本章」开始播放后，当前章的音频块一经入队，应用就在后台把**下一章**按同样的音色/语速逐块合成进 WAV 缓存（不播放、不打断当前朗读）。当前章还在播放时，下一章通常已经准备好。
2. **自动接续**：当前章播放结束且存在下一章时，自动加载下一章并开始朗读；由于缓存已预热，章节切换几乎无等待。

- 关闭「连续朗读」后：不再预合成、也不会自动跳章（仍可手动点「下一章」后朗读）。
- 「朗读本页」在「连续朗读」开启时也会自动翻页：当前可视页读完 → 向下滚动一页继续读；读到本章末尾 → 自动进入下一章第一页。
- **预合成已提前**：第一句音频开始播放时就在后台预合成下一章（不再等整章合成结束）；合成状态会显示「正在合成 x/y · 预合成下一章」。预合成会先让出 600 ms 缓冲，尽量不影响当前章优先合成。
- 预合成会消耗 MiMo 请求额度（按下一章文本量），不需要时可取消勾选。
- 预合成使用独立后台任务；用户停止、切章、返回书架或关闭窗口时会立即取消。
- 预合成与当前合成共用 Rust 侧合成锁：若二者刚好撞上，当前播放会短暂重试，不会失败。

### 标点符号不会被朗读

按句切分后，旧版本会把整句原样送去合成，句首/句尾的引号、括号、句号等有时会被 TTS 读出来。现在 Rust 合成前会做一次「朗读文本清洗」：

- 去掉引号、括号、书名号等符号（句内的也去掉）；
- 去掉句首/句尾的标点（。！？，；：… 等）；
- 纯标点、纯空白片段直接跳过，不送去合成；
- 保留句内逗号、顿号等用于自然停顿的标点，语音节奏不受影响。

例如实际发给 MiMo 的文本：

```text
“你好，世界。这是标点测试！”  →  你好，世界。这是标点测试
```

> 如果仍听到某个特定符号（例如省略号“……”或破折号“——”）被读出来，告诉我具体符号，我可以把它加入清洗/替换列表。

### 文字跟踪

阅读页顶部的「文字跟踪」勾选项（默认开启）：

- 朗读时按**句子**合成音频，每一句与正文中的字符区间一一对应；
- 播放到哪一句，就在正文中用半透明黄色高亮该句，并自动滚动到可视区域；
- **滚动按“高亮所在的字符位置”定位，而不是按整段**：中文长文常把一整段渲染成一个 TextBlock，段落可能比一屏还高；旧实现只把“段落”滚进视野，高亮在段落中后部时依然可能在屏幕外（表现为“高亮在走、页面不动”）。现在按字符在段落中的比例估算行位置，高亮一旦超出视口 12%–88% 的安全区就滚动，把它带回视口约 35% 处；
- 句子跨段落时逐段高亮；停止/切章/关闭页面时自动清除高亮；
- 句级跟踪不依赖云端时间戳；开启「逐字」后进一步用音频时长做线性插值，得到逐字推进效果；
- 按句合成会让 TTS 请求数量变多（每句一次），MiMo 通道的费用/频率会相应增加；不需要跟踪时可关闭该勾选（仍按句合成，仅不做高亮/滚动）。

> 排查用：设置环境变量 `READER_DEBUG_SCROLL=1` 启动后，滚动决策会写入 `%TEMP%\reader-scroll.log`（`offset / block / y / viewTop / height / desired`），便于确认“为什么这一句没有滚动”。

### 阅读进度

- 滚动停止 2 秒防抖保存；切换章节、返回书架、关闭窗口立即保存。
- 打开书籍时读取 `chapter_index + char_offset`，布局完成后滚动到对应段落。

## 验证

```powershell
# 端到端脚本：
# 有 MIMO_API_KEY 时验证 MiMo 合成；否则自动使用本机 Piper
powershell -ExecutionPolicy Bypass -File scripts\verify.ps1

# Rust 单元测试
cargo test --manifest-path reader-core\Cargo.toml
```

UI 验收清单：

1. 书架显示示例书封面、标题「拾页示例：星辰彼岸」、作者与章节数。
2. 打开书籍，正文中文排版正常；目录可跳章。
3. 滚动到第三章任意位置 → 关闭应用 → 重新打开 → 回到同一章节同一段落。
4. 「朗读本页 / 朗读本章」：MiMo 首块约 2–5 秒出声；暂停/继续/停止有效；合成期间界面可操作。
5. 「朗读设置」可切换 MiMo / Piper，保存后状态栏显示当前通道与音色数。
6. 右键书架卡片可删除书籍；删除后重新导入正常。
7. 未配置 MiMo Key 时：朗读按钮禁用并提示配置方式；阅读进度等功能不受影响。

## FFI 函数（MVP）

| 函数 | 说明 |
| --- | --- |
| `native_ping() -> i32` | 链路检测 |
| `native_import_book(path)` | 导入 EPUB，返回书籍 JSON |
| `native_get_books()` | 书架列表 |
| `native_get_book(book_id)` | 书籍详情 + 目录 |
| `native_get_chapter(book_id, index)` | 章节段落 |
| `native_delete_book(book_id)` | 删除书籍（级联进度/封面） |
| `native_save_progress(book_id, chapter, offset)` | 保存进度 |
| `native_load_progress(book_id)` | 读取进度 |
| `native_get_tts_config()` / `native_set_tts_config(json)` | TTS 通道/Key/音色配置 |
| `native_list_voices()` | 当前通道音色列表 |
| `native_synthesize(text, voice_id, length_scale)` | 合成 WAV，返回本地路径 |
| `native_cancel_synthesize()` | 取消当前合成 |
| `native_free_string(ptr)` | 释放 Rust 分配的字符串 |

TTS 配置 JSON（napi 入参，部分字段即可）：

```json
{
  "provider": "mimo",
  "mimoApiKey": "sk-...",
  "mimoBaseUrl": "https://api.xiaomimimo.com/v1",
  "mimoModel": "mimo-v2.5-tts",
  "mimoVoice": "冰糖"
}
```

## 设计说明

### EPUB 解析

- `epub-parser` 负责元数据、正文纯文本与图片（保留段落换行）。
- 由于该 crate 的 `Page` 不暴露 href，额外用 `quick-xml` 解析 `container.xml`、OPF、NCX（或 EPUB3 nav），把目录项精确映射到 spine 页序号；解析失败时退回「目录顺序 / 首行标题 / 第 N 章」。
- 导入时把章节文本写入 SQLite，阅读与朗读不再依赖原 EPUB 文件。

### 小米 MiMo TTS

- OpenAI 兼容接口：`POST https://api.xiaomimimo.com/v1/chat/completions`，模型 `mimo-v2.5-tts`。
- 请求头使用 `api-key: $MIMO_API_KEY`；待朗读文本放在 `messages` 中 `role=assistant` 的 `content`。
- 响应 `choices[0].message.audio.data` 为 base64 WAV；Rust 解码并校验 `RIFF/WAVE` 后写入缓存。
- API Key 优先级：环境变量 `MIMO_API_KEY` → 本机设置；只返回 `mimoApiKeySet` 给 UI。
- 合成结果按「通道 + 文本 + 音色 + 模型 + 语速」SHA-256 缓存；同一段文字第二次朗读直接命中。
- 「朗读本章」时，当前章合成完成后会启动后台任务，把下一章逐块合成进缓存；本章播放结束可自动接续下一章（见上文「连续朗读」）。后台任务在停止/切章/关闭时取消，不与交互式合成抢锁（冲突时交互式合成自动重试）。
- 429/5xx 自动退避重试（1s/2s/4s，最多 3 次）；超时 15s 连接 / 120s 读取。

### Piper 离线备用

- Rust 以子进程调用 `piper.exe`（`CREATE_NO_WINDOW`），stdin 传 UTF-8，输出 WAV。
- 路径不硬编码：优先使用设置，其次环境变量 `PIPER_PATH` / `PIPER_VOICES_DIR` / `PIPER_ESPEAK_DATA`，再其次数据目录与程序目录下的 `piper/`、`voices/`。
- 中文模型默认 `zh_CN-huayan-medium`，实时率约 0.15。

### 为什么不用 piper-rs？

目标机没有 MSVC C++ 工作负载，`piper-rs → espeak-rs-sys → CMake/bindgen` 构建链不可用；官方预编译 Piper 已验证可离线合成中文，因此作为备用通道保留。MiMo 成为默认通道后，Piper 只负责断网/无额度场景。

## 数据与配置

数据目录：`%LOCALAPPDATA%\ReaderApp`

```text
reader.db            SQLite（books / chapters / reading_progress / settings）
covers/              导入时提取的封面
voices/              Piper 模型（可选）
piper/               Piper 运行时（可选）
tts-cache/           合成 WAV 缓存（7 天或 500 MB 上限自动清理）
```

数据库表：

```sql
books(id, title, author, language, identifier, cover_path, source_path, chapter_count, added_at)
chapters(book_id, idx, title, content, char_count)
reading_progress(book_id, chapter_index, char_offset, updated_at)
bookmarks(id, book_id, chapter_index, char_offset, note, created_at)
chapter_anchors(book_id, chapter_index, label, char_offset)
settings(key, value)   -- ttsConfig / reader.settings / secrets.migrated
```

### API Key 的本地加密存储

MiMo API Key 与第三方角色分析 API Key **不再以明文写入数据库**：

```text
明文 --DPAPI CryptProtectData（当前 Windows 用户 + 应用级 entropy）--> dpapi:v1:<base64>
```

- 落库形式：`settings.ttsConfig` 中的 `mimoApiKey` / `roleApiKey` 都是 `dpapi:v1:...` 密文；
- 读取时在 Rust 内解密，只用于发起 HTTPS 请求，**不会回传给前端**；「朗读设置」里只显示「已配置；留空保持不变」；
- **旧数据自动迁移**：启动时若发现明文 Key（老版本写入），会自动加密并写回；
- **残留清理**：迁移后执行一次 `VACUUM` + `PRAGMA wal_checkpoint(TRUNCATE)`，把旧明文从数据库空闲页与 `-wal` 文件里清掉（`secrets.migrated` 标记保证只做一次）；
- 加密绑定**当前 Windows 用户 + 当前机器**：把 `reader.db` 拷到别的机器/别的用户下，Key 无法解密，需要在「朗读设置」重新填写；
- 环境变量 `MIMO_API_KEY` / `ROLE_API_KEY` 仍然优先，且由用户自行管理（本应用不写环境变量）；
- 若需要彻底清除密钥，可在「朗读设置」里把 Key 清空后保存。

> 朗读时发送到小米服务器的只有待朗读文本与音色参数，不会发送书籍文件或阅读进度。

**实测**：迁移后数据库与 `-wal` 中 `mimoApiKey`/`roleApiKey` 均为 `dpapi:v1:` 密文，明文残留 0 处；真实 MiMo 合成成功（解密后的 Key 可用），发布版朗读 36 秒无异常。

## 常见问题

**Q：朗读按钮是灰色的，提示未配置 MiMo API Key？**
设置用户环境变量 `MIMO_API_KEY` 后**重启应用**；或打开「朗读设置」填写 Key。注意环境变量优先于应用内设置。

**Q：MiMo 返回 401 / 余额不足？**
检查 Key 是否有效、账户是否有余额/套餐；控制台地址：<https://platform.xiaomimimo.com/console/api-keys>。

**Q：MiMo 返回 429？**
触发限速（100 RPM）。应用会自动重试；请降低朗读频率或稍后再试。

**Q：想离线朗读？**
安装 Piper（`scripts\setup-piper.ps1`），在「朗读设置」中切换到 Piper；之后断网也能读。

**Q：手机上（浏览器版）点朗读提示“播放失败 / 没声音”？**
手机浏览器普遍**禁止非用户点击触发的自动播放**：网页要先把整页文本发去合成，几秒后才调用播放，这时已被系统拦截。
新版处理方式：

1. 点击「朗读本页/本章」后，如果被拦截，朗读栏会出现醒目的 **「▶ 点击播放」** 按钮——再点它即可（这次点击直接触发播放）；
2. 服务端音频已支持 HTTP Range（206），iOS/Android 可以正常流式播放和拖动；
3. 如果仍失败，状态栏会显示具体原因（如“格式不支持”“网络错误”“媒体错误码 N”）。建议
   用手机**系统浏览器/Edge/Chrome** 打开，避开微信/QQ 内置浏览器；并确认手机与电脑在同一 Wi‑Fi、
   Windows 防火墙允许了 8757 端口、服务没有被关闭；
4. 手机端更适合用 Piper 离线音色或已缓存过的章节（首次合成 MiMo 需要等待数秒）。

**Q：浏览器版页面能打开，但手机上点朗读后出现「▶ 点击播放」是故障吗？**
不是。这是移动端自动播放策略的正常兜底：点一次即可开始，之后同一章会连续播放。

**Q：启动时报缺少 Windows App Runtime？**
安装 [Windows App SDK 1.8 运行时](https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads)，或在 `ReaderApp.csproj` 设置 `<WindowsAppSDKSelfContained>true</WindowsAppSDKSelfContained>` 后重新发布。

**Q：导入 EPUB 失败？**
不支持 DRM、PDF/MOBI/AZW3；损坏文件会返回中文错误。EPUB3 仅有 `nav.xhtml` 时会尝试解析，失败则退回启发式章节标题。

## 已知限制

- 仅支持 EPUB（不含 DRM）；MOBI / AZW3 / PDF 明确列为 non-goal。
- 未打包（unpackaged）x64 应用，未提供 MSIX 安装包。
- MiMo 通道需要联网与有效额度；离线请切换 Piper。
- 书内搜索目前是逐章扫描，未启用 FTS5（winsqlite3 支持，但当前数据量下扫描已足够快，150 章约 0.06 s）；书籍规模再大时可升级。
- 章节内锚点只对**新导入**且目录含 `#fragment` 的 EPUB 生效；已导入的旧书不会补算锚点。
- 排版主题作用于阅读页正文与背景；窗口标题栏仍沿用系统标题栏颜色。
- 逐字/句内进度按「块内字数比例」插值估算，与真实发音可能略有偏差；不是强制对齐（forced alignment）。
  同理，合成块内各句的边界时间是按字数推算的，跟踪粒度仍是“句”。
- 多音色下角色→音色映射固定（旁白=当前音色、男=白桦、女=冰糖），且多音色时不做下一章预合成。
- API Key 加密绑定**当前 Windows 用户**：拷贝 `reader.db` 到其他机器/用户后需要重新填写 Key；
  环境变量 `MIMO_API_KEY` / `ROLE_API_KEY` 属于用户自行管理的明文凭据，不在本应用加密范围内。
- 高对比度只在检测到系统开关时切换到系统配色，未做单独的对比度主题调色。
- 云同步、多窗口/分屏、移动端不在路线图内。
- MiMo、Piper 与语音模型分别遵循其上游许可证；本仓库不包含模型/密钥。

## 技术验证记录

| 链路 | 结果 |
| --- | --- |
| Rust cdylib 构建（无 MSVC C++ 工作负载） | ✅ |
| WinUI 3 非打包启动 | ✅ |
| P/Invoke UTF-8 中文往返 + 内存释放 | ✅ |
| EPUB 中文解析（元数据/TOC/正文/封面） | ✅ |
| SQLite（winsqlite3）读写 | ✅ |
| winsqlite3 版本/FTS 能力 | ✅ SQLite 3.53.4，ENABLE_FTS5=1 |
| 书架搜索（书名/作者过滤） | ✅ UI 实测：2 → 1 → 0 → 2 条 |
| 书内搜索（Rust `search_book`） | ✅ 真实 150 章书实测：关键词 0.06 s 返回；偏移与阅读页坐标系一致（单元测试断言） |
| 搜索跳转 + 命中高亮 | ✅ UI 实测：跳到“开篇”并蓝色高亮“路明非” |
| 语速滑块（播放器倍率） | ✅ 缓存命中对比：1.0× = 42.7 s，1.8× = 26.0 s，实时生效 |
| Rust 单元测试（导入/章节/进度/去重/MiMo 配置） | ✅ 3 passed |
| 阅读位置恢复（chapter 1 / offset 500 → 打开后首段 449） | ✅ 截图验证 |
| 滚动防抖保存（offset 449 → 589）与关闭保存 | ✅ |
| 关闭应用 → 重新打开恢复到 offset 589 | ✅ |
| Piper 中文合成（RTF≈0.15） | ✅ |
| MiMo 请求结构（model/messages/audio.voice）与 base64 WAV 响应解析 | ✅ 本地 mock 服务验证 |
| MiMo 401 错误处理与中文提示 | ✅ 真实接口返回 `Invalid API Key` |
| MiMo 通道 UI（音色列表、状态栏、合成、播放完成） | ✅ mock 联调 + 真实 Key 播放截图 |
| 后台预合成下一章 / 连续朗读 | ✅ 第一句开始播放即启动预合成，章节自动接续 |
| 播放预缓冲（避免句间停顿） | ✅ 约 12 秒缓冲；MiMo 当前合成与预合成并行 HTTP |
| 多音色 AI 分角色 | ✅ 真实 MiMo：角色分析 + 旁白/男/女音色切换，规则回退 |
| 跨片段引号对话角色判断 | ✅ 完整上下文 + inQuote 标记 + 引号后叙述拆分；用户示例输出 5 句 female + 1 句 narrator |
| 行文引用词不换声 | ✅ “GG”、“Good Game” 等短引用按旁白处理，不触发多音色 |
| 同一段引号不换声 | ✅ 连续引号片段强制同一角色（单元测试验证），避免一句里男女声/旁白来回切换 |
| 停止后继续 | ✅ 记录最后朗读位置，再点「朗读本章」从停止句继续 |
| 暂停稳定（不会被后台补合成自动恢复） | ✅ 暂停后 12 s 截图逐像素对比：正文区域 **0 像素变化**；状态栏持续「已暂停」；点「继续朗读」后恢复（1.2 万/4.1 万像素变化） |
| 合成块合并（减少请求数、消除停顿） | ✅ MiMo 边合成边播实测：22 请求 / 435 s 音频；播放 79.0 s 墙钟 vs 79.1 s 媒体时间（比例 1.00），0 次卡顿 |
| 发布版 MiMo 分块播放 + 暂停/继续 | ✅ 13 句 → 5 块 / 5 次请求；播放段媒体/墙钟比例 1.00 与 0.99，0 次卡顿；暂停 6 s 稳定「已暂停」，继续后状态立即回到「朗读中…」 |
| 闪退诊断与防护 | ✅ 正常关闭写 `exit`；强制结束进程后下次启动记录 `previous session ended abnormally`；原生回调全部加释放判断与异常吞噬 |
| 完整预合成 | ✅ 可选，仅短页/短章（≤40 句）生效；长章自动边合成边播，避免长时间等待 |
| 第三方角色分析 API（OpenAI 兼容） | ✅ 已用用户配置的 StarAPI/GLM 实测：Bearer Key、角色数组解析 |
| API Key DPAPI 加密存储 + 旧数据迁移 | ✅ 7 个 Rust 测试通过；真实库迁移后 db/-wal 中均为 `dpapi:v1:` 密文、明文残留 0；真实 MiMo 合成成功 |
| 真实 MiMo：预合成提前 + 自动续章 + 文字跟踪 | ✅ 3 章验证书：t8 显示「正在合成 3/4 · 预合成下一章」，t20 已进入第二章，t35 进入第三章 |
| 朗读本页自动翻页 | ✅ 当前页读完自动下滚一页，章末自动进下一章 |
| 标点清洗（引号/括号/句首句尾标点不朗读） | ✅ mock 抓包验证（真实 MiMo 走同一清洗路径） |
| 文字跟踪（按句高亮 + 自动滚动） | ✅ 长段落/大字号实测：offset 161→滚到 370，317→778，436→1111，高亮始终在视口内 |
| 应用图标（PNG → 多尺寸 ICO、exe 资源 + 标题栏） | ✅ |
| 便携版发布（self-contained + WinAppSDK 自包含） | ✅ 未安装运行时可直接启动 |
| MiMo 缓存命中（同文本第二次 0 ms） | ✅ |
| **MiMo 真实 Key 端到端合成** | ✅ 2.09 s 合成 4.64 s 音频（24 kHz mono WAV），UI 朗读完成 |
| 真实 EPUB 解析（150 章网文，含封面/目录/正文） | ✅ 导入、目录、正文渲染正常 |
| MediaPlayer 播放 WAV | ✅ |
| 含中文路径的 XAML 编译 | ✅ |
| 朗读设置对话框（通道/Key/BaseURL/Model/音色） | ✅ UIA 截图验证 |
| 书架搜索（书名/作者过滤 + Esc/Enter） | ✅ UI 实测：3 本 → 1 本 → Esc 清空 3 本 → Enter 打开第一本 |
| 书内搜索（正文 + 标题、跳转高亮、F3 导航、Esc 清除） | ✅ 真实 150 章书籍；状态栏确认「已定位到搜索结果（蓝色高亮）」「已清除搜索高亮」 |
| 排版设置（字体/字号/行距/边距/主题） | ✅ 对话框实时预览 + 保存；浅色主题截图确认 |
| 书签（添加/列表/跳转/删除/去重） | ✅ UI 实测「已添加书签（共 1 条）」；Rust 单测覆盖重复位置去重 |
| 章节内锚点（NCX `#fragment` → 字符偏移） | ✅ 合成测试 EPUB：锚点定位 318 / 606，点击目录可滚动到章节内部 |
| 跟读（朗读同步阅读进度） | ✅ Piper 朗读两句后停止，进度从 0 变为 offset 101 |
| 逐字跟踪（句内按音频时长推进） | ✅ 截图确认句内部分高亮逐步扩展 |
| 正文右键「从这里开始朗读」/书签/复制 | ✅ 菜单出现并由「从第 2 段开始朗读」触发合成（32 段中的后续段落） |
| 键盘快捷键（Ctrl+F/F3/空格/方向键/PageUp/PageDown/Esc） | ✅ SendKeys 实测：Ctrl+F 打开搜索、方向键滚动（段落 top 256→0）、Esc 清除高亮 |
| **浏览器版 WebUI（Vue3 + WinUI on Web）** | ✅ 31/31 自动化断言通过（书架/阅读/朗读/暂停/逐字/搜索/F3/书签/排版/目录/右键），真实 Edge 无控制台错误 |
| 浏览器版真实 MiMo 通道 | ✅ 真实加密 Key：2 秒内出声、文字跟踪 ranges=1、暂停 4.77→4.77 秒稳定、无报错 |
| 独立服务（开发/无桌面环境） | ✅ `reader-server.exe`（薄封装同一实现）启动后 `GET /` 200；日常使用不需要它 |
| **WebUI 移动端适配** | ✅ 390×844 竖屏 / 844×390 横屏自动化 **16/16 通过**：无横向溢出、两列书架、☰ 菜单、折叠朗读栏、目录、朗读 + 文字跟踪、长按菜单「从这里开始朗读」 |
| 移动端回归（桌面不受影响） | ✅ 同一构建桌面端 e2e **31/31 通过**，控制台/page 错误 0 |
| **应用内启动 WebUI（无脚本）** | ✅ 桌面版点「浏览器版」→ 进程内服务：`GET /` 200、令牌 32 位、`/api/health` 与 `/api/books` 正常；**独立 reader-server 进程数 0**；点「停止服务」后端口关闭；关闭应用后端口释放 |
| 应用内局域网模式（手机访问） | ✅ 勾选「允许手机/平板访问」后监听 `0.0.0.0:8757`，本机与局域网地址访问首页均 200 |
| **手机播放兼容性修复** | ✅ `/audio/*` 支持 Range：`bytes=0-99` 返回 **206** + `Content-Range: bytes 0-99/N`（100 字节）、`bytes=-50` 返回 50 字节；模拟移动端 `play()` 被拦截后出现「▶ 点击播放」，点击后成功出声、状态「朗读中…」、无控制台错误（在应用内启动的服务上实测） |
| **旁白识别准确率优化** | ✅ `cargo test --lib` **20/20**：漏闭引号按段结算不吞旁白、长引用/短夹引仍判旁白、引号后提示语性别识别、AI 角色标签容错解析；桌面版 C# 引号检测同步更新 |
| **桌面版对话框实时状态** | ✅ UIA 实测对话框显示「实时状态」「拾页示例：星辰彼岸 · 第一章 启程」「正在朗读」「合成进度：3/4（75%）」「正在朗读：林舟推开窗户…」；数据来自 Web 页面 `/api/webui/status` 回报 |
| Web 端状态回报接口 | ✅ `POST /api/webui/status` 后 `GET` 返回 `{state,bookTitle,chapterTitle,currentText,synthDone,synthTotal,updatedAt}`；playing/paused/stopped 三态实测正确、心跳刷新及时 |
| **锁屏媒体信息（Media Session）** | ✅ 手机 UA 下实测：`MediaMetadata.title` = 当前句（`夜色像一层薄薄的墨…`）、`artist` = 章节、`album` = 书名；`playbackState` playing/paused/none 正确切换；`document.title` = `▶ 当前句` 并在停止后恢复；系统「下一首」映射跳段生效 |
| **朗读连续性优化** | ✅ 移动端缓冲目标 MiMo 35s / Piper 20s（桌面 20s/8s）；下一块预加载实测 `preloadAudio.readyState=4`；合成失败自动重试 2 次、请求 120s 超时；缓冲时状态栏/对话框显示「缓冲中」 |
| **“停在 6/228 不动”修复** | ✅ 根因是预加载 `<audio>` 缺少 `ended` 事件：第 2 块后不再续播且合成进入等待。修复后长章节 90 秒实测：index 0→4、合成 0→12、`maxBufferingRun=0s`、无控制台错误 |
| 桌面端回归（本次改动后） | ✅ `e2e.mjs` **31/31**；移动端 `e2e-mobile.mjs` **16/16**；控制台/page 错误 0 |
| 便携版内置 WebUI | ✅ `dist/ReaderApp-win-x64` 含 `web/dist`，发布版 ReaderApp.exe 同样可应用内启动/停止；桌面快捷方式直接指向该目录，无需下载/解压 |
| WebUI 局域网模式（手机访问） | ✅ `READER_WEB_HOST=0.0.0.0`：监听 `0.0.0.0:8771`，回环与非回环网卡地址访问首页均 200；`start-web-lan.cmd` 已打包 |

## 关于 AI 辅助开发

本项目在开发过程中使用了 **DeepSeek** 模型进行辅助（代码编写、文档整理与问题排查），部分代码与文案由 AI 协作生成。AI 产物可能存在偏差或遗漏，**如在使用中发现任何问题，请及时联系我们**——通过 [GitHub Issues](https://github.com/fguyfguiyytu/ReaderApp/issues) 提交反馈，我们会尽快核实并修复。

## 许可

本项目代码采用 MIT 许可；第三方组件（epub-parser、rusqlite、ureq、Piper、MiMo TTS、语音模型）遵循各自许可证。
