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

## 已修复的缺陷记录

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
