# ReaderApp WebUI

用 **WinUI on Web**（[Furry-Xiyi/WinUIonWeb](https://github.com/Furry-Xiyi/WinUIonWeb)，Vue 3 WinUI 风格控件库）
实现的浏览器版阅读器。前端只负责渲染与播放，数据、EPUB 解析、搜索、书签、TTS 全部由本地 Rust 服务
（`reader-server`，复用 `reader-core`）提供，因此 **功能与桌面版对齐、数据互通**。

## 功能

- 书架：导入（文件上传）/ 删除 / 按书名作者搜索（Esc 清空、Enter 打开第一本）
- 阅读：目录（含章节内锚点）、上一章/下一章、阅读进度自动保存与恢复
- 搜索：书内搜索（正文 + 章节标题）、结果跳转并高亮、F3/Shift+F3 命中导航、Esc 清除高亮
- 书签：添加当前位置 / 列表 / 跳转 / 删除
- 排版：字体、字号、行距、页边距、主题（深色/浅色/护眼），实时预览并保存
- 朗读：MiMo / Piper 通道、音色选择、语速（0.6×–1.8× 用浏览器 playbackRate）、
  朗读本页/本章、暂停/继续/停止、连续朗读（本页播完自动翻页、章末自动下一章）
- 文字跟踪：当前句高亮 + 自动滚动；「逐字」按句内音频进度推进；「跟读」同步保存阅读进度
- 多音色：服务端用 MiMo 文本模型或第三方 OpenAI 兼容 API 判断旁白/男/女并分配音色
- 右键段落：从这里开始朗读 / 在本段添加书签 / 复制本段
- 键盘：Ctrl+F、F3 / Shift+F3、空格暂停、←/→ 与 PageUp/PageDown 翻页、Esc 关闭面板/清除高亮
- 安全：服务只监听 127.0.0.1，每次启动随机令牌注入页面（`X-Reader-Token`），API Key 仍 DPAPI 加密存库

## 桌面版内置启动（推荐，无需脚本）

WebUI 的 HTTP 服务已经内嵌进桌面版 `ReaderApp.exe`（Rust `reader_core` 里的 `webui` 模块，
`tiny_http` 在进程内监听），**日常使用不需要任何脚本或额外 exe**：

1. 打开「拾页阅读」；
2. 点书架右上角 **「浏览器版」** → 「启动并打开浏览器」；
3. 想用手机访问就勾选「允许手机/平板访问」，启动后对话框会显示局域网地址；
4. 再次点「浏览器版」可「打开浏览器」或「停止服务」；关闭桌面版会一并停止。

桌面版发布时会自动把 `web/dist` 复制到 `ReaderApp-win-x64/web/dist`（见 `scripts/publish.ps1`）。

## 锁屏 / 通知栏显示当前朗读文字（Media Session）

网页无法调用原生 Android `MediaSessionCompat`，但可用 **Web Media Session API** 达到等价效果：

- `navigator.mediaSession.metadata`：`title` = **当前正在朗读的句子**，`artist` = 章节名，
  `album` = 书名，`artwork` = 应用图标。iOS 锁屏/控制中心会把 title 当歌名显示（改歌名当歌词），
  Android Chrome/Edge 通知栏与锁屏媒体卡片也读取同一份元数据；
- `playbackState`：playing / paused / none 与朗读状态同步；`setPositionState` 同步进度；
- 锁屏媒体按键：播放/暂停/停止/上一章/下一章/前后跳一段（映射到 `skipChunk`）；
- 不支持 Media Session 的浏览器：退化为更新 `document.title`（`▶ 当前句`），部分系统锁屏仍会显示；
- 停止或离开页面时恢复网页标题、`playbackState='none'`。

> 厂商 ROM 的“锁屏歌词”读取的是私有字段，网页 API 拿不到；系统媒体卡片显示当前句 + 书名是浏览器能达到的上限。
> 需要原生级锁屏歌词/前台服务保活，需要额外的 Android/iOS WebView 壳。

## 朗读连续性（减少“读着读着停一会”）

- 修复：预加载下一块的 `<audio>` 原先缺少 `ended` 事件，导致第二块播完后不再续播（表现为进度停住）；
  现在预加载元素同样挂 `ended/error` 处理；
- 移动端缓冲目标：MiMo **35 秒**、Piper **20 秒**（桌面 20/8 秒）；播放中保持 +20 秒前瞻；
- 合成并发 6 / 每批 6 块；合成请求 120 秒超时后自动重试；
- 下一块提前用第二个 `<audio>` 预加载（`readyState=4`），块间切换空档更小；
- 合成失败自动重试 2 次（0.7s/1.4s 退避）；
- 缓冲不足时状态栏显示「缓冲中…」，合成完成后自动继续；
- 锁屏后浏览器可能冻结页面 JS，单块播完后可能无法自动衔接——建议用系统浏览器，或需要原生壳。

以下脚本/独立服务仅用于开发或无桌面环境：`scripts/run-web.ps1`、`scripts/publish-web.ps1`、
`reader-server.exe`。

## 桌面版对话框实时显示 Web 朗读状态

浏览器里朗读时，桌面版「浏览器版」→「浏览器版运行中」对话框会实时显示：

- 书名 · 章节名、**合成进度**（`3/4（75%）` + 进度条）、**正在朗读的文字**（当前句）；
- 状态：正在朗读 / 已暂停 / 等待点「▶ 点击播放」/ 已停止 / 出错原因；
- 页面关闭或切走后 15 秒显示“页面已停止更新”。

实现：

- `ReaderPage.vue` 通过 `api.setPlaybackStatus()` → `POST /api/webui/status` 回报状态
  （状态变化立即回报，播放中每 2.5 秒心跳；离开页面/停止时回报 stopped）；
- 服务端把状态存在内存里，`GET /api/webui/status` 读取；桌面版通过 FFI
  `native_webui_playback_status` 每 0.7 秒刷新对话框；
- 只在本机内存中，不落库、不出网。

## 旁白识别准确率（多音色）

WebUI 与服务端共享角色分析逻辑（`reader-core/src/webui/segment.rs` + `tts.rs`）：

- 引号按段落结算（漏写闭引号不会吞掉后续旁白）；
- 长引用/术语/书名不再因为“引号内容长”被误判为对白；
- 片段需 ≥50% 字符落在对话引号内才算对白（旁白夹短引用仍是旁白）；
- 说话人性别优先看提示语中动词前的代词/最近性别线索；
- AI 提示词强调“旁白优先”，只给片段附近上下文，兼容中文角色标签与对象数组输出。

`cargo test --lib` 共 **20/20** 通过（含新增的旁白识别回归用例）。

## 开发 / 构建

```powershell
# 安装依赖（首次）
npm --prefix web install

# 开发（前端热更新；API 需要本地服务，见下）
npm --prefix web run dev

# 构建静态站点
npm --prefix web run build

# 启动服务（自动构建缺失的前端，并打开浏览器）
powershell -ExecutionPolicy Bypass -File scripts\run-web.ps1

# 发布独立服务（可选，默认只生成目录、不打包 zip）
powershell -ExecutionPolicy Bypass -File scripts\publish-web.ps1
```

本地服务：

```powershell
cargo build --release --manifest-path reader-server\Cargo.toml
reader-server\target\release\reader-server.exe
# 打开 http://127.0.0.1:8757/
```

可用环境变量：`READER_WEB_PORT`（默认 8757）、`READER_WEB_DIR`（静态站点目录）、
`READER_APP_DATA`（数据目录，默认 `%LOCALAPPDATA%\ReaderApp`）。

## 手机上使用（同一局域网）

服务默认只监听回环地址；手机/平板访问需要局域网监听：

- **桌面版（推荐）**：书架点「浏览器版」时勾选「允许手机/平板访问」，启动后对话框显示局域网地址；
- 独立服务（开发用）：设置 `READER_WEB_HOST=0.0.0.0` 启动 `reader-server.exe`，
  或 `$env:READER_WEB_HOST='0.0.0.0'; powershell -ExecutionPolicy Bypass -File scripts\run-web.ps1`；
  服务窗口会打印 `手机/平板访问: http://<本机IP>:8757/`。

- Windows 防火墙首次可能询问，选择「专用网络」允许即可；
- 局域网模式请只在**可信网络**使用（API 仍需随机令牌，但同网段设备能打开页面）；
- 手机上可通过浏览器菜单「添加到主屏幕」，以 PWA 独立窗口使用（manifest 已提供）。

## 移动端适配

手机/平板浏览器可直接使用同一套页面，无需单独打包：

- **响应式布局**：`≤760px` 或「手机横屏（高度 ≤540px）」自动切换为移动布局；
  - 书架两列网格、卡片紧凑、搜索框占满一行；
  - 阅读页隐藏桌面工具栏，改为右上角 **☰ 菜单**（搜索/书签/排版/朗读设置/目录/展开朗读选项）；
  - 朗读栏只保留「朗读本页 / 朗读本章 / 暂停 / 停止 / 更多」，音色、语速、连续/跟踪/逐字/跟读收进「更多」；
  - 目录侧栏宽度 `min(340px, 88vw)`，对话框 `94vw`，右键菜单自动限制在视口内。
- **触屏交互**：
  - 段落 **长按 500ms** 弹出「从这里开始朗读 / 添加书签 / 复制本段」（长按后不会被随后的 click 立刻关掉）；
  - 所有按钮/输入框 `touch-action: manipulation`，点击区域 ≥36–40px；
  - 手势滚动、`clamp()` 自动收窄页边距（设置里的大边距在手机上不会把正文挤成一条）。
- **安全区与地址栏**：`viewport-fit=cover` + `env(safe-area-inset-*)`，适配 iPhone 刘海/底部横条；
  `height: 100dvh` 避免移动浏览器地址栏伸缩导致页面抖动。
- **PWA**：提供 `manifest.webmanifest` + `icon-192/512/maskable`、`theme-color`、`apple-touch-icon`，
  手机浏览器可「添加到主屏幕」以独立窗口打开。
- **自动播放解锁**：首次触摸时用静音 WAV 解锁 `Audio` 元素并 `resume()` AudioContext；
  合成完成时如果手机浏览器仍拦截 `play()`，朗读栏会显示 **「▶ 点击播放」**，点它即可在用户手势内开始播放；
  `/audio/*` 已支持 HTTP Range（206），兼容 iOS/Android 的流式播放与拖动；
- **播放失败排查**：状态栏会显示具体原因（格式不支持/网络错误/媒体错误码），建议使用系统浏览器
  （Edge/Chrome）而非微信/QQ 内置浏览器，并确认同一 Wi‑Fi、防火墙放行 8757、服务未停止。
- **横屏**：手机横屏同样使用移动布局，压缩上下栏高度，正文可视区域更大。

移动端验收（真实 Chromium 触摸事件）：

```powershell
node web\scripts\e2e-mobile.mjs http://127.0.0.1:8757
```

覆盖：390×844 竖屏无横向溢出、两列书架、桌面工具栏隐藏、菜单展开、目录、朗读高级选项折叠/展开、
朗读出声 + 文字跟踪、长按菜单与「从这里开始朗读」、844×390 横屏无溢出且顶栏不过高。

## 自动化验收

需要本机 Edge（`msedge.exe`）：

```powershell
# 全功能验收（31 项断言：书架/阅读/朗读/暂停/逐字/搜索/F3/书签/排版/目录/右键）
node web\scripts\e2e.mjs http://127.0.0.1:8757

# 真实 MiMo 通道冒烟
node web\scripts\e2e-mimo.mjs http://127.0.0.1:8757
```

截图输出到 `docs/web-screenshots/`。

## 许可证说明

- `winuionweb` 采用 **GPL-3.0-only**（见 `node_modules/winuionweb/LICENSE`）。
  本目录（`web/`）使用该库，因此按 GPL-3.0 兼容方式分发；桌面版其余代码仍为 MIT。
- 本 WebUI 与 Microsoft 无关；WinUIonWeb 是独立实现的第三方项目。
