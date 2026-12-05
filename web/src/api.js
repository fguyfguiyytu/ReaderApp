// ReaderApp 本地服务 API 封装（契约见 docs/WEB_API.md）。
// 安全：所有 /api 请求都带 X-Reader-Token；token 由服务端注入 index.html。

const TOKEN_KEY = 'readerapp.token'

function resolveToken() {
  if (typeof window !== 'undefined' && window.__READER_TOKEN__) {
    return window.__READER_TOKEN__
  }
  try {
    return localStorage.getItem(TOKEN_KEY) || ''
  } catch {
    return ''
  }
}

export function setToken(token) {
  try {
    localStorage.setItem(TOKEN_KEY, token)
  } catch {
    /* ignore */
  }
}

async function request(method, path, { body, isBlob, contentType, timeoutMs = 0 } = {}) {
  const headers = { 'X-Reader-Token': resolveToken() }
  const controller = timeoutMs > 0 && typeof AbortController !== 'undefined' ? new AbortController() : null
  let timer = null
  let payload = body
  if (body !== undefined && !(body instanceof Blob) && typeof body !== 'string') {
    headers['Content-Type'] = 'application/json'
    payload = JSON.stringify(body)
  } else if (typeof body === 'string' && !contentType) {
    headers['Content-Type'] = 'application/json'
  }
  if (contentType) headers['Content-Type'] = contentType

  if (controller) {
    timer = setTimeout(() => controller.abort(), timeoutMs)
  }
  let response
  try {
    response = await fetch(path, { method, headers, body: payload, signal: controller?.signal })
  } catch (error) {
    if (error?.name === 'AbortError') {
      throw new Error(`请求超时（${Math.round(timeoutMs / 1000)} 秒），请重试`)
    }
    throw error
  } finally {
    if (timer) clearTimeout(timer)
  }
  if (!response.ok) {
    let message = `请求失败（${response.status}）`
    try {
      const data = await response.json()
      message = data?.error?.message || message
    } catch {
      /* ignore */
    }
    throw new Error(message)
  }
  if (isBlob) return response.blob()
  const text = await response.text()
  if (!text) return null
  try {
    return JSON.parse(text)
  } catch {
    return text
  }
}

const get = (path, options) => request('GET', path, options)
const post = (path, body, options) => request('POST', path, { ...options, body })
const put = (path, body) => request('PUT', path, { body })
const del = (path) => request('DELETE', path)

export const api = {
  health: () => get('/api/health'),
  books: () => get('/api/books'),
  importBook: (file) =>
    request('POST', `/api/books/import?filename=${encodeURIComponent(file.name)}`, {
      body: file,
      contentType: 'application/epub+zip',
    }),
  deleteBook: (id) => del(`/api/books/${id}`),
  bookDetail: (id) => get(`/api/books/${id}`),
  chapter: (id, index) => get(`/api/books/${id}/chapters/${index}`),
  plan: (id, index, { startOffset = 0, maxChars = 160, chunkChars = 180, chunkSegments = 4 } = {}) =>
    get(
      `/api/books/${id}/chapters/${index}/plan?maxChars=${maxChars}` +
        `&chunkChars=${chunkChars}&chunkSegments=${chunkSegments}&startOffset=${startOffset}`,
    ),
  search: (id, q, limit = 50) =>
    get(`/api/books/${id}/search?q=${encodeURIComponent(q)}&limit=${limit}`),
  bookmarks: (id) => get(`/api/books/${id}/bookmarks`),
  addBookmark: (id, data) => post(`/api/books/${id}/bookmarks`, data),
  deleteBookmark: (bookmarkId) => del(`/api/bookmarks/${bookmarkId}`),
  progress: (id) => get(`/api/books/${id}/progress`),
  saveProgress: (id, data) => put(`/api/books/${id}/progress`, data),
  readerSettings: () => get('/api/settings/reader'),
  saveReaderSettings: (data) => put('/api/settings/reader', data),
  ttsSettings: () => get('/api/settings/tts'),
  saveTtsSettings: (data) => put('/api/settings/tts', data),
  voices: () => get('/api/voices'),
  roles: (payload) => post('/api/roles', payload),
  synth: (items, scale = 1.0) => post('/api/tts', { items, scale }, { timeoutMs: 120000 }),
  cancelSynth: () => post('/api/tts/cancel', {}),
  // 把朗读状态（合成进度/当前文字）回报给本地服务，桌面版「浏览器版」对话框会实时显示。
  setPlaybackStatus: (data) => post('/api/webui/status', data),
  coverUrl: (bookId) => `/covers/${bookId}`,
  audioUrl: (relative) => relative,
}
