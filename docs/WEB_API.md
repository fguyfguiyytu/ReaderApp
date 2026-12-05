# ReaderApp Web API（本地服务契约）

桌面版 ReaderApp 的 **WebUI** 由一个本地 Rust HTTP 服务提供数据与 TTS，浏览器只做渲染与播放。
服务复用 `reader_core`（同一个 SQLite 数据库、同一套 MiMo/Piper 配置），因此 **桌面版与 Web 版共享书架、进度、书签、排版与朗读设置**。

- 监听：`127.0.0.1`（仅本机），默认端口 `8757`，可用环境变量 `READER_WEB_PORT` 覆盖
- 静态站点：默认 `<exe 所在目录>/web/dist`，可用 `READER_WEB_DIR` 覆盖
- 数据目录：沿用 `reader_core` 的 `READER_APP_DATA` / `%LOCALAPPDATA%\ReaderApp`
- 编码：请求/响应均为 UTF-8 JSON（除文件上传与音频/封面二进制）

## 安全约定（必须实现）

1. 启动时生成随机 token（32 位 hex），仅本机可见：
   - 服务端把 `<script>window.__READER_TOKEN__="<token>";</script>` **注入到 `index.html` 的 `</head>` 之前**再返回；
   - 所有 `/api/*` 请求必须带请求头 `X-Reader-Token: <token>`，否则返回 `403 {"error":{"code":"FORBIDDEN","message":"缺少或错误的访问令牌"}}`；
   - 不返回 `Access-Control-Allow-Origin`（浏览器同源策略即可阻止第三方站点调用）。
2. `/api/settings/tts` 永不返回明文 Key，只返回 `mimoApiKeySet` / `roleApiKeySet` 布尔值（沿用 `TtsConfigDto`）。
3. 服务只监听 127.0.0.1，不对外网开放。

## 通用响应约定

- 成功：HTTP 200 + 直接 JSON（**不再**使用 `{ok,data}` 信封）
- 失败：HTTP 400/403/404/500 + `{"error":{"code":"...","message":"中文说明"}}`
- 分页/上限：搜索默认 50，最大 200

## 数据类型（camelCase，与 `reader-core/src/models.rs` 一致）

```ts
BookDto { id, title, author?, coverPath?, chapterCount, language?, addedAt, lastChapterIndex, progressPercent }
ChapterDto { index, title, paragraphs: string[], charCount }
TocItemDto { label, displayLabel, chapterIndex, charOffset, isAnchor }
SearchResultDto { chapterIndex, chapterTitle, charOffset, matchLength, snippet, matchInTitle }
BookmarkDto { id, bookId, chapterIndex, chapterTitle, charOffset, note?, createdAt }
ProgressDto { chapterIndex, charOffset }
ReaderSettingsDto { fontFamily, fontSize, lineHeight, margin, theme, followTts, wordTracking }
TtsConfigDto { provider, configured, error?, piperPath?, voicesDir?, espeakDataDir?, defaultVoiceId?,
               mimoBaseUrl, mimoModel, mimoVoice, mimoApiKeySet, multiVoice,
               roleApiBaseUrl, roleApiModel, roleApiKeySet, fullPreSynthesize }
VoiceDto { id, displayName, modelPath, language?, quality? }
SegmentDto { start, length, text, quote }         // start/length 为该章文本的字符区间（段落间双换行）
ChunkDto { text, voice, totalChars, segments: { start, length }[] }
```

## 接口

### 1. 健康检查

`GET /api/health` → `{ "ok": true, "version": "0.2.0", "provider": "mimo", "ttsConfigured": true }`

### 2. 书架

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/api/books` | `BookDto[]` |
| POST | `/api/books/import?filename=book.epub` | 请求体为 EPUB 原始字节；保存到临时文件后调用 `epub_import::import_book`，返回 `BookDto`；重复导入返回同一本 |
| DELETE | `/api/books/{id}` | 删除书籍（级联进度/书签/锚点），返回 `{"ok":true}` |
| GET | `/api/books/{id}` | `{ book: BookDto, chapters: {index,title,charCount}[], toc: TocItemDto[] }` |
| GET | `/api/books/{id}/chapters/{index}` | `ChapterDto` |
| GET | `/covers/{bookId}` | 封面图片二进制（按扩展名给 content-type；无封面 404） |
| GET | `/covers/{bookId}.png` | 同上的兼容写法 |

### 3. 文本切分与朗读计划（关键）

`GET /api/books/{id}/chapters/{index}/plan?maxChars=160&chunkChars=180&chunkSegments=4&startOffset=0`

返回：

```json
{
  "chapterIndex": 0,
  "title": "第一章",
  "text": "整章文本（段落用 \\n\\n 连接，与桌面版偏移一致）",
  "segments": [ { "start": 0, "length": 7, "text": "第一章", "quote": false } ],
  "chunks": [
    { "text": "第一句第二句", "voice": "苏打", "totalChars": 24,
      "segments": [ { "start": 0, "length": 7 }, { "start": 7, "length": 17 } ] }
  ]
}
```

- `startOffset > 0` 时先对整章文本做 `substring(startOffset)`，再切分并把 `start` 偏移加回 `startOffset`（支持“从上一次停止位置继续”）。
- 切分规则与桌面版 `TextChunker.SplitSegments` 完全一致（在 `。！？；…!?;\n”」』` 处断句，单段 ≤ maxChars，跳过纯标点/空白段）。
- `quote` 字段：该段是否处于对话引号内（“”「」『』 的配对状态，跨段延续）。
- `chunks`：同音色的相邻段合并，单块 ≤ chunkChars 字且 ≤ chunkSegments 段。
- `voice` 分配：
  - 未开启 `multiVoice`：全部使用当前音色（MiMo 为 `config.mimoVoice`，Piper 为 `defaultVoiceId`）；
  - 开启 `multiVoice` 且 provider=mimo：调用 `tts::analyze_roles`（传入完整章节文本与 quote 标记）得到每段角色，映射：
    `narrator → 当前音色`，`male/elder_male → 白桦`，`female/elder_female/child → 冰糖`；
    AI 失败时回退规则判断（由 `analyze_roles` 内部处理）。

### 4. 搜索 / 书签 / 进度

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/api/books/{id}/search?q=关键词&limit=50` | `SearchResultDto[]`（含章节标题命中） |
| GET | `/api/books/{id}/bookmarks` | `BookmarkDto[]` |
| POST | `/api/books/{id}/bookmarks` | body `{chapterIndex, charOffset, note?}` → `BookmarkDto`（同位置去重更新备注） |
| DELETE | `/api/bookmarks/{bookmarkId}` | `{"ok":true}` |
| GET | `/api/books/{id}/progress` | `ProgressDto` |
| PUT | `/api/books/{id}/progress` | body `ProgressDto` → `{"ok":true}` |

### 5. 设置

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/api/settings/reader` | `ReaderSettingsDto` |
| PUT | `/api/settings/reader` | body `ReaderSettingsDto` → 保存后返回保存结果 |
| GET | `/api/settings/tts` | `TtsConfigDto`（不含明文 Key） |
| PUT | `/api/settings/tts` | body 为 `TtsConfigInput`（camelCase，字段全部可选；`mimoApiKey`/`roleApiKey` 传空串表示清除，传非空则加密保存） |
| GET | `/api/voices` | `VoiceDto[]`（MiMo 8 个预置 + Piper 本地音色） |
| POST | `/api/roles` | body `{segments: string[], context: string, quoteFlags: boolean[]}` → `{roles: string[]}` |

### 6. TTS 合成

`POST /api/tts`

```json
{ "items": [ { "text": "合成文本", "voice": "苏打" } ], "scale": 1.0 }
```

- 返回：

```json
{ "results": [ { "url": "/audio/<sha256>.wav", "durationMs": 4640, "cached": false, "error": null } ] }
```

- 服务端按顺序合成每一个 item，**最多 3 个并发**（Piper 内部串行由 reader_core 保证）；
- 每个结果写入 reader_core 的 WAV 缓存（`%LOCALAPPDATA%\ReaderApp\tts-cache`），`url` 可直接给浏览器 `Audio` 播放；
- 单个 item 失败时该条 `error` 填中文说明，`url` 为空，其余照常返回；
- `scale` 固定 1.0（语速由浏览器 `playbackRate` 控制，与桌面版一致）。

`POST /api/tts/cancel` → `{"cancelled": true}`（调用 `tts::TtsRuntime` 取消标志，让正在进行的 MiMo 请求尽快返回）

`GET /audio/{hash}.wav` → 从 tts 缓存目录读取该 WAV 返回（`audio/wav`，支持 `Range` 可选）

### 7. 静态站点

- `GET /` → `web/dist/index.html`（注入 token）
- `GET /assets/*`、`GET /fonts/*`、`GET /favicon.ico` → 对应静态文件（正确 content-type：js/css/svg/png/woff2/ico/json）
- 其他非 `/api`、非 `/audio`、非 `/covers` 路径 → 返回 `index.html`（SPA 回退）
- 若 `web/dist` 不存在：返回 `503` 与中文提示“WebUI 尚未构建，请先在 web 目录执行 npm run build”

## 启动方式（交付要求）

- 新增 crate：`reader-server/`（`Cargo.toml` + `src/main.rs` + 可选 `src/segment.rs`），依赖：
  `reader-core = { path = "../reader-core" }`、`tiny_http = "0.12"`、`serde_json = "1"`、`serde = { version = "1", features = ["derive"] }`
- 启动：`cargo build --release --manifest-path reader-server/Cargo.toml` 后运行 `reader-server\target\release\reader-server.exe`
- 启动日志打印：`ReaderApp WebUI: http://127.0.0.1:<port>/`、静态目录、数据目录
- 额外提供 `scripts/run-web.ps1`：若 `web/dist` 不存在则先 `npm --prefix web install; npm --prefix web run build`，然后启动服务并 `Start-Process` 打开默认浏览器

## 验收（子任务必须自测）

1. 用**临时数据目录**（`READER_APP_DATA` 指向临时目录）启动服务，`/api/health` 200；
2. 上传 `samples/sample.epub`（`POST /api/books/import?filename=sample.epub` 原始字节）→ 书架出现 3 章书；
3. `GET /api/books/{id}`（含 toc）、`chapters/0`、`plan`（segments+chunks 非空，chunk 字数 ≤180）；
4. 搜索“母亲”能返回结果；新增/列出/删除书签；保存/读取进度；
5. `GET/PUT /api/settings/reader`、`GET /api/settings/tts`（不含明文 Key）；
6. 未带 token 的 `/api/books` 必须 403；
7. `GET /audio/..` 与静态文件（可用占位 `web/dist/index.html`）可访问；
8. 无编译警告、`cargo build --release` 通过。
