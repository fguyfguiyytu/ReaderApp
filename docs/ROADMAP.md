# 功能路线图（按优先级）

> 来源：用户 2026-11 功能建议。原则：先补阅读器基本盘，再做体验增强，最后考虑格式扩展。
> 技术前提已确认：系统自带的 `winsqlite3.dll` 为 **SQLite 3.53.4**，`ENABLE_FTS5=1`、`ENABLE_FTS4=1`、`ENABLE_FTS3=1`，因此书内搜索可以走 FTS5，不需要额外引入 SQLite 依赖。

## P0 — 阅读器基本盘

### 1. 搜索 — ✅ 已完成（2026-11）

#### 1.1 书架搜索 — ✅

- 书架右上角搜索框，按书名/作者即时过滤；
- 无匹配显示提示，清空恢复全部；
- 实测：2 本 → 输入“龙族”1 本 → 无匹配 0 本 → 清空 2 本。

#### 1.2 书内搜索 — ✅

- Rust `native_search_book(book_id, query, limit)` → `SearchResultDto`：
  `chapterIndex / chapterTitle / charOffset / matchLength / snippet`；
- 实现方式：在 `chapters` 表上逐章扫描（`to_lowercase` 后子串匹配），
  `charOffset` 使用阅读页坐标系（段落用两个换行连接），实测与页面偏移完全一致；
- 前端：阅读页「搜索」按钮 → 对话框，防抖 250 ms 输入即搜，最多 50 条；
- 点击结果：切换章节 → 滚动到命中位置 → 蓝色高亮；
- 性能：150 章真实书籍查询耗时约 0.06 s；
- 已知取舍：未启用 FTS5（虽然 winsqlite3 支持）。当前数据量下扫描已足够快，
  后续书籍规模增大时可加 `chapter_fts` 虚拟表 + `trigram` 分词。

### 2. 排版设置 — ✅ 已完成（2026-11）

- 设置项：字体、字号（14–28）、行距（1.4–2.2）、页边距、主题（深色 / 浅色 / 护眼）；
- 存储：复用 `settings` 表（`reader.typography.*`），FFI 提供 get/set；
- 应用：
  - 正文字体/字号/行距/边距实时生效；
  - 主题切换同时更新窗口背景、正文卡片、目录/搜索面板；
  - 朗读高亮、搜索命中高亮在浅色/护眼主题下保持可读；
- 验收：切换后立即生效；重启后保持；三种主题下正文与高亮对比度正常。

### 3. 书签 — ✅ 已完成（2026-11）

- 表结构：
  ```sql
  CREATE TABLE IF NOT EXISTS bookmarks (
      id           INTEGER PRIMARY KEY AUTOINCREMENT,
      book_id      TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
      chapter_index INTEGER NOT NULL,
      char_offset  INTEGER NOT NULL,
      note         TEXT,
      created_at   TEXT NOT NULL DEFAULT (datetime('now'))
  );
  CREATE INDEX IF NOT EXISTS idx_bookmarks_book ON bookmarks(book_id, chapter_index);
  ```
- FFI：`list_bookmarks(book_id)`、`add_bookmark(...)`、`delete_bookmark(id)`；
- UI：
  - 阅读页「书签」按钮：添加/取消当前位置书签；
  - 书签列表：章节、时间、备注（首版备注可后置为纯文本输入）；
  - 点击跳转；
- 验收：添加后出现在列表；重启后仍在；跳转位置准确；删除生效。

## P1 — 阅读体验增强

### 4. 跟读模式（同步阅读进度）— ✅ 已完成（2026-11）

- 新增开关「跟读」：朗读时把 `reading_progress` 更新到当前朗读句；
- 复用现有 `_lastSpokenOffset`（TTS 文本位置），按现有防抖策略保存；
- 关闭时保持当前“朗读与阅读进度解耦”的行为；
- 验收：开启朗读并跟读，关闭应用再打开，恢复到停止时朗读句附近。

### 5. 章节内锚点 — ✅ 已完成（2026-11）

- 导入时解析 NCX/nav 的锚点（`#fragment`），映射到章节段落索引；
- `ChapterSummaryDto`/TOC 项增加 `anchorOffset`（可选）；
- 目录点击带锚点时先跳章再滚到对应段落；无锚点保持章首；
- 验收：EPUB3 nav / EPUB2 NCX 中带锚点的目录项可定位到章节内部。

### 6. 无障碍 — ⚠️ 部分完成（2026-11）

- 主要控件补 `AutomationProperties.Name` / `HelpText`；
- 键盘：
  - `←/→` 或 `PageUp/PageDown` 翻页/滚动；
  - `Ctrl+F` 打开搜索；
  - `Space` 暂停/继续朗读；
  - `Esc` 关闭面板；
- 高对比度主题：跟随系统高对比度设置，保证正文/按钮/高亮可读；
- 验收：仅键盘可完成打开书、翻页、搜索、朗读控制；Narrator 能读出主要按钮名称。

## P2 — 远期 / 记录即可

- **更多格式**：MOBI/AZW3/PDF 列为 non-goal（当前仅 EPUB，不做 DRM）；
- **逐字卡拉 OK 跟踪** — ✅ 已实现（2026-11）：按「已播放时长 / 该句音频时长」插值推进句内高亮，暂停时同步暂停；
- **标注/笔记**：书签已支持备注字段；划词标注与笔记导出仍未做；
- **多窗口 / 分屏**、云同步、移动端：不在当前路线图。

## 本轮已完成（2026-11）

| 功能 | 实现要点 | 验证 |
| --- | --- | --- |
| 排版设置 | `reader.settings`（字体/字号/行距/边距/主题/跟读/逐字），Rust 夹取越界值，实时预览 | 浅色主题截图 + 持久化 CLI 查询 |
| 书签 | `bookmarks` 表 + 级联删除；同位置去重更新备注 | UI 添加成功；Rust 单测去重 |
| 跟读 | 朗读位置按 2 s 节流写入 `reading_progress`；停止时固定最后句 | Piper 朗读后进度 0 → 101 |
| 章节内锚点 | 导入时解析 `#fragment`，取锚点元素文本回定位到正文偏移 | 合成书锚点 318 / 606；目录点击可定位 |
| 逐字跟踪 | `TtsService` 提供每句音频时长，UI 60 ms 定时器插值 | 截图确认句内高亮渐进 |
| 右键菜单 | 从这里开始朗读 / 添加书签 / 复制本段 | 菜单触发后从第 2 段开始合成（32 段） |
| 键盘与无障碍 | Ctrl+F、F3/Shift+F3、空格、方向键、PageUp/PageDown、Esc；主要控件补 `AutomationProperties.Name` | SendKeys 实测滚动/搜索/清除高亮 |
| 搜索细节 | 标题命中、F3 命中导航、Esc 清除高亮、书架 Esc/Enter | 状态栏提示验证 |

### 仍待后续

- 划词标注与笔记导出；
- FTS5 全文索引（书籍规模增大后再做）；
- MSIX 安装包；
- 多音色角色→音色可配置映射；
- 标题栏跟随阅读主题。

## 建议实施顺序

1. ~~书架搜索~~ ✅
2. ~~书内搜索~~ ✅
3. ~~排版设置~~ ✅
4. ~~书签~~ ✅
5. ~~跟读模式~~ ✅
6. ~~章节内锚点~~ ✅
7. ~~无障碍与键盘~~ ✅（键盘 + AutomationProperties；高对比度仅跟随系统）
8. ~~逐字跟踪~~ ✅
9. 远期项（格式扩展/云同步等）

## 已完成里程碑：浏览器版 WebUI（2026-12）

目标：用 [WinUI on Web](https://github.com/Furry-Xiyi/WinUIonWeb)（Vue 3 的 WinUI 风格控件库）做浏览器 UI，
功能与桌面版对齐，数据互通。

架构：

- `reader-server/`（Rust，tiny_http）：复用 `reader-core` 的 SQLite 与 TTS，提供 REST API、
  静态站点、音频/封面文件；只监听 127.0.0.1，启动生成随机 token 注入 `index.html`
  （`/api/*` 需 `X-Reader-Token`，防第三方站点调用本地 API）。
- `web/`（Vue 3 + Vite + winuionweb）：书架 / 阅读 / 搜索 / 书签 / 排版 / 朗读设置、
  合成块播放引擎（20 秒缓冲、3 路并行、暂停不自动恢复、逐字跟踪、连续朗读/预取下一章）、
  键盘快捷键、右键段落菜单。
- 契约与接口文档：[`docs/WEB_API.md`](WEB_API.md)。

验收：

- 浏览器自动化（puppeteer-core + 本机 Edge）：**31/31 断言通过**，无控制台错误；
- 真实 MiMo 通道：加密 Key 解密后正常合成，文字跟踪/暂停稳定性验证通过；
- 独立服务包默认只生成目录（不打包 zip），桌面版无需独立服务；
  `start-web.cmd` / `stop-web.cmd` 可用。

许可证：`winuionweb` 为 GPL-3.0-only，`web/` 目录按 GPL-3.0 兼容方式分发；其余代码 MIT。

### WebUI 移动端适配（2026-12）

- 响应式断点：`≤760px` 或手机横屏（`orientation: landscape and max-height: 540px`）切换移动布局；
- 书架两列、搜索框占满、卡片紧凑；阅读页工具栏收敛为 ☰ 菜单，朗读栏折叠（更多按钮展开音色/语速/选项）；
- 触屏长按 500ms 弹出段落菜单；按钮点击区域加大、`touch-action: manipulation`；页边距 `clamp()` 自适应；
- 安全区 `env(safe-area-inset-*)` + `100dvh`；`viewport-fit=cover`；
- PWA manifest + 192/512/maskable 图标 + theme-color，可添加到主屏幕；
- 首次触摸静音解锁 Audio（缓解移动端异步播放被拦截）；
- 验收：`web/scripts/e2e-mobile.mjs` 在 390×844 与 844×390 下 **16/16** 通过；
  桌面端 `e2e.mjs` 同构建 **31/31** 通过，无控制台错误。

### WebUI 内嵌进桌面版（应用内启动，无脚本）

- 把 HTTP 服务从独立 `reader-server.exe` 移入 `reader-core/src/webui/`（`tiny_http` 进程内监听），
  桌面版经 FFI `native_start_webui` / `native_stop_webui` / `native_webui_status` 控制；
- 桌面版书架新增「浏览器版」按钮：启动/打开浏览器/停止服务，勾选后支持局域网（手机/平板）访问；
- 关闭桌面版自动停止服务；全程无额外进程、无控制台窗口、无脚本；
- 发布脚本自动把 `web/dist` 复制进 `ReaderApp-win-x64/web/dist`；
- 验收：应用内启动后 `/` 200、令牌注入、`/api/health`、`/api/books` 正常，独立服务进程 0；
  停止后端口关闭；局域网监听 `0.0.0.0:8757` 可访问；发布版 ReaderApp.exe 同样通过。

### WebUI 手机播放兼容修复（2026-12）

- 原因：合成是异步的，手机浏览器禁止“非点击触发”的 `play()`，因此桌面浏览器正常、手机提示播放失败；
- 前端：点击朗读时同一手势内用静音 WAV 保温音频会话；真正播放被拦截时显示 **「▶ 点击播放」**，
  由用户手势同步启动；媒体错误按 code 映射成中文提示（格式不支持/网络/解码/中断）；
- 服务端：`/audio/*` 支持 `Range` 请求（206 + `Content-Range` + `Accept-Ranges`），
  兼容 iOS Safari/Android 的流式播放与进度拖动；
- 验收：Range 分段 100/50 字节正确；模拟 `play()` 被拦截后按钮出现、点击后成功出声、无控制台错误
  （在 ReaderApp 进程内启动的服务上实测通过）。

### 旁白识别准确率 + 朗读状态可视（2026-12）

- 引号配对改为**按段落结算**：漏写闭引号只影响当前段落，不再把后续旁白整章吞进对话；
- 对话引号判定更严格（必须句内标点/提示语/冒号/段首+句末标点），长引用、术语、书名不再误判对话；
- 片段按“对话字符覆盖率 ≥50%”判定，旁白夹短引用仍用旁白音色；
- 说话人性别识别优先取提示语动词前的代词/最近性别线索；AI 提示词“旁白优先” + 聚焦上下文 + few-shot，
  并兼容中文角色标签/对象数组输出；
- 桌面版 C# 的引号检测与规则回退同步更新；`cargo test --lib` 20/20 通过；
- Web 页面实时回报朗读状态（合成进度/当前文字）到 `POST /api/webui/status`，
  桌面版「浏览器版运行中」对话框每 0.7 秒刷新显示（书名章节、进度条、`合成进度：3/4（75%）`、当前句），
  页面关闭/切走 15 秒提示“已停止更新”。

### 锁屏媒体信息 + 朗读连续性（2026-12）

- 浏览器 Web Media Session：metadata.title = 当前朗读句（iOS 锁屏/控制中心“歌名歌词”），
  artist=章节、album=书名、artwork=图标；playbackState 与播放状态同步；锁屏按键播放/暂停/停止/
  上一章/下一章/前后跳段映射到朗读引擎；不支持时退化为 `document.title`；
- 移动端缓冲目标加大（MiMo 35s / Piper 20s）；下一块用第二个 `<audio>` 预加载（readyState=4）；
  合成失败重试 2 次；缓冲不足显示「缓冲中…」；
- 修复“读着读着停住（如 6/228 不动）”：预加载 `<audio>` 缺少 `ended` 事件，补上后长章节连续播放；
  合成并发 6、每批 6 块、播放中 +20s 前瞻、120s 超时重试；缓冲状态同步显示到桌面对话框；
- 已知限制：网页锁屏后 JS 可能被冻结，块间衔接可能停止；原生级锁屏歌词/前台服务需 WebView 壳（未做）；
- 验收：媒体元数据/状态切换/跳段、预加载、桌面 e2e 31/31、移动端 16/16。

## 已修复的缺陷记录

- **书架卡片“有些地方点不开”**（2026-12）：
  原因有四处叠加：
  1. 卡片模板根 `Grid` 只有 200px 宽且带外边距，item 是 224px——右侧/下方 24–28px 区域里悬停有高亮但缺少可命中的背景；
  2. 封面的 `Image` 与占位大字 `TextBlock` 参与命中测试，遮挡了部分区域的点击；
  3. 加载用的 `ProgressRing` 常驻可见且可命中，落在卡片中心时会吞掉点击；
  4. `GridViewItem` 默认 4px 外边距形成卡片之间“看得见点不到”的缝隙。
  修复：卡片根 Grid 改为铺满整个 item（224px）+ 透明背景 + 内部 padding；装饰性 `Image/TextBlock` 设
  `IsHitTestVisible=False`；`ProgressRing` 设 `IsHitTestVisible=False` 并在空闲时 `Collapsed`；
  `GridViewItem` 样式基于 `DefaultGridViewItemStyle` 去掉 margin/padding 让卡片无缝相邻；
  同时给卡片补 `AutomationProperties.Name`（读屏读出书名）与 Enter/Space 打开。
  验证：对卡片 30 个采样点（含四角、中心、padding 区域）逐个真实点击，**30/30 都能打开**；
  卡片相邻处点击命中后一张卡；右键删除菜单正常；键盘 Enter 可打开。

- **API Key 明文存储**（2026-12）：
  旧版本把 MiMo / 第三方角色 API Key 以明文 JSON 存在 SQLite `settings.ttsConfig`。
  修复：新增 `secret` 模块用 Windows DPAPI（`CryptProtectData`，附加应用级 entropy）加密，
  落库为 `dpapi:v1:<base64>`；读取时在 Rust 内解密，UI 只拿 `mimoApiKeySet` 布尔值。
  启动时自动把历史明文迁移为密文，并执行一次 `VACUUM` + `wal_checkpoint(TRUNCATE)` 清理残留明文
  （`secrets.migrated` 标记幂等）。
  验证：真实库迁移后 db 与 -wal 中仅剩 `dpapi:v1:` 密文、明文残留 0 处；
  Rust 测试覆盖加密往返、旧明文迁移、清空 Key、损坏密文容错；真实 MiMo 合成成功。

- **朗读听一会停一会**（2026-12）：
  MiMo 单次 TTS 请求有 3–4 秒固定开销（与字数关系不大），逐句合成时吞吐仅略高于实时，
  网络抖动即缓存枯竭、出现停顿。修复：**合成块合并** —— 把同一音色的相邻短句合并成
  ≤180 字 / ≤4 句再请求，请求数降到约 1/3；缓冲目标提到 20 秒（Piper 8 秒）；MiMo 并行度提到 3。
  实测（34 块、22 次请求、435 秒音频）：播放墙钟 79.0 s vs 媒体 79.1 s，比例 1.00，0 次卡顿。
  块内句子起止时间按字数比例插值，逐句高亮/逐字跟踪保持可用。

- **闪退排查与崩溃防护**（2026-12）：
  应用无法稳定复现闪退，因此先补齐诊断能力并加固崩溃高发路径：
  - `%LOCALAPPDATA%\ReaderApp\crash.log`：XamlUnhandled / AppDomain / UnobservedTask 异常堆栈；
  - `%LOCALAPPDATA%\ReaderApp\session.log`：启动写 start、关闭写 exit，缺少 exit 时下次启动记录
    “previous session ended abnormally”；
  - `READER_DEBUG_TTS=1` 输出合成/播放时间线到 `%TEMP%\reader-tts.log`；
  - 原生播放回调（MediaEnded/MediaFailed/PlaybackStateChanged/ItemChanged/跟踪定时器）全部加
    `_disposed` 判断与 try/catch；`Dispose` 先解绑事件再释放；窗口关闭清理异常只记日志不抛。
  验证：正常关闭 exit code 0 并写 exit 标记；强制结束进程后下次启动正确记录异常结束标记。

- **暂停后会自己恢复播放**（2026-12）：
  长章节是“边合成边播”，后台合成每补一个音频块都会执行 `if (playbackStarted && state != Playing) _player.Play();`
  —— 用户暂停时状态是 `Paused`，同样命中这个条件，于是**暂停约一秒后又继续播**。
  修复：`TtsService` 增加 `_userPaused` 标记（暂停时置真、继续/停止时清零），
  所有自动 `Play()` 分支都要求 `!_userPaused` 且状态不是 `Paused`；状态栏在暂停期间也不再被合成进度覆盖。
  验证：龙族长章节（1584 段，合成持续进行）暂停 12 s 后截图逐像素对比正文区域 0 变化，状态栏稳定「已暂停」；
  点「继续朗读」后播放恢复（截图差异 4.1 万像素）。

- **朗读时页面不跟随高亮滚动**（2026-11）：
  旧实现用 `TextBlock.StartBringIntoView` 把“整段”滚进视野。中文长文常把一整段渲染成一个 TextBlock，
  段落可能比一屏还高，把段落顶部对齐到 30% 后高亮仍可能在屏幕外，表现为“高亮在走、页面不动”。
  修复：`EnsureOffsetVisible(chapterOffset)` —— 按“字符在段落中的比例”估算纵坐标，
  高亮超出视口 12%–88% 安全区时用 `ChangeView` 把它带回视口约 35% 处；
  验证（大字号 28 px、长章节）：offset 161 → 滚动 370，317 → 778，436 → 1111，截图确认高亮始终可见。
  额外提供 `READER_DEBUG_SCROLL=1` 环境变量输出滚动决策日志到 `%TEMP%\reader-scroll.log`。

- **语速滑块无效**（2026-11）：原因是语速被转成 `length_scale` 送给 TTS，
  MiMo 模型经常忽略提示词中的语速指令，导致“调了没反应”。
  修复：合成固定用中性语速，语速改由 `MediaPlayer.PlaybackSession.PlaybackRate` 实时控制，
  实测 1.0× 42.7 s / 1.8× 26.0 s（同一段缓存音频）。

## 验收基线

- 不破坏现有朗读/文字跟踪/书签以外的阅读进度恢复；
- 搜索与书签数据只落在本地 `%LOCALAPPDATA%\ReaderApp\reader.db`；
- 所有新增 FFI 返回统一 `{ok,data}` / `{ok:false,code,error}` 包裹；
- 发布包仍需保持便携、自包含、无额外运行时依赖。
