<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, shallowRef, watch } from 'vue'
import { Button, CheckBox, ContentDialog, PasswordBox, TextBox } from 'winuionweb'
import { api } from '../api'
import { TtsEngine } from '../tts'
import { createMediaSession } from '../mediaSession'

const props = defineProps({ bookId: { type: String, required: true } })
const emit = defineEmits(['back'])

const book = ref(null)
const chapters = ref([])
const toc = ref([])
const chapter = ref(null)
const paragraphs = ref([])
const joinedText = ref('')
const paraOffsets = ref([])
const settings = reactive({
  fontFamily: 'Microsoft YaHei UI',
  fontSize: 18,
  lineHeight: 34,
  margin: 36,
  theme: 'dark',
  followTts: false,
  wordTracking: false,
})
const ttsConfig = ref(null)
const voices = ref([])
const voiceId = ref('')
const speed = ref(1.0)
const continuous = ref(true)
const trackText = ref(true)
const wordTrack = ref(false)
const followRead = ref(false)
const statusText = ref('准备中…')
const chapterIndex = ref(0)
const resumeOffset = ref(0)
const scrollEl = ref(null)
const bodyEl = ref(null)
const paraRefs = ref([])
const tocOpen = ref(false)
const playing = ref(false)
const paused = ref(false)
const busy = ref(false)
const needGesture = ref(false)
const ctx = reactive({ show: false, x: 0, y: 0, index: 0 })
const mobileMenuOpen = ref(false)
const ttsExpanded = ref(false)
const search = reactive({ open: false, query: '', results: [], index: -1, busy: false })
const bookmarks = reactive({ open: false, items: [], busy: false })
const typo = reactive({ open: false, draft: null })
const typoOriginal = ref(null)
const ttsDialog = reactive({ open: false, draft: null, keyInput: '', roleKeyInput: '' })
const typoDialog = ref(null)
const ttsContentDialog = ref(null)
const progressLoaded = ref(false)
const lastMode = ref('chapter')
const pageStartOffset = ref(0)
const pageEndOffsetValue = ref(null)

let engine = null
let lastFollowSave = 0
let lastSavedOffset = -1

// ---------------- 朗读状态回报（桌面版对话框显示） ----------------
let playbackState = 'stopped'
let playbackHeartbeat = null
let lastPlaybackPostAt = 0
let lastPlaybackPayload = ''
let lastReadingPosition = { start: -1, length: 0 }

function currentReadingText() {
  const { start, length } = lastReadingPosition
  if (start < 0 || length <= 0) return ''
  const text = joinedText.value.slice(start, start + length)
  // 章节标题行通常也被切进第一个片段，回报给桌面版时略过，避免“正在朗读：第一章 …”。
  const title = (chapter.value?.title || '').trim()
  if (title && text.replace(/\s+/g, '') === title.replace(/\s+/g, '')) {
    return ''
  }
  return text
}

function buildPlaybackPayload(state, extra = {}) {
  return {
    state,
    bookTitle: book.value?.title || '',
    chapterTitle: chapter.value?.title || '',
    currentText: currentReadingText(),
    synthDone: engine?.nextToSynthesize || 0,
    synthTotal: engine?.chunks?.length || 0,
    ...extra,
  }
}

function postPlaybackStatus(state, extra = {}, force = false) {
  playbackState = state
  if (!force && Date.now() - lastPlaybackPostAt < 600) return
  lastPlaybackPostAt = Date.now()
  const payload = buildPlaybackPayload(state, extra)
  const key = JSON.stringify(payload)
  if (key === lastPlaybackPayload) return
  lastPlaybackPayload = key
  api.setPlaybackStatus(payload).catch(() => {})
}

function startPlaybackHeartbeat() {
  if (playbackHeartbeat) return
  playbackHeartbeat = setInterval(() => {
    if (['synth', 'playing', 'paused', 'needs-gesture', 'buffering'].includes(playbackState)) {
      lastPlaybackPayload = ''
      postPlaybackStatus(playbackState, {}, true)
    }
  }, 2500)
}

function stopPlaybackHeartbeat() {
  if (playbackHeartbeat) {
    clearInterval(playbackHeartbeat)
    playbackHeartbeat = null
  }
}

function onPageHide() {
  postPlaybackStatus('stopped', { currentText: '' }, true)
  stopPlaybackHeartbeat()
}

const bodyStyle = computed(() => ({
  fontFamily: settings.fontFamily,
  fontSize: `${settings.fontSize}px`,
  lineHeight: `${settings.lineHeight}px`,
}))
// 页边距通过 CSS 变量传给 .reader-scroll（窄屏会用 clamp 自动收窄）。
const readerStyle = computed(() => ({
  '--reader-margin': `${settings.margin}px`,
}))
const themeClass = computed(() => `reader-theme-${settings.theme}`)
const voiceOptions = computed(() => voices.value)
const mimoVoiceOptions = computed(() =>
  voices.value.filter((voice) => /[\u4e00-\u9fa5]/.test(voice.displayName)),
)

function icon(glyph) {
  return glyph
}

// ---------------- 加载 ----------------

async function loadAll() {
  try {
    const detail = await api.bookDetail(props.bookId)
    book.value = detail.book
    chapters.value = detail.chapters || []
    toc.value = detail.toc || []
    const [readerSettings, config, voiceList, progress] = await Promise.all([
      api.readerSettings(),
      api.ttsSettings(),
      api.voices(),
      api.progress(props.bookId),
    ])
    Object.assign(settings, readerSettings || {})
    ttsConfig.value = config
    voices.value = voiceList || []
    voiceId.value = config?.defaultVoiceId || voiceList?.[0]?.id || ''
    wordTrack.value = !!settings.wordTracking
    followRead.value = !!settings.followTts
    const index = Math.min(Math.max(progress?.chapterIndex || 0, 0), Math.max(0, chapters.value.length - 1))
    progressLoaded.value = true
    await loadChapter(index, progress?.charOffset || 0)
    updateStatus('朗读就绪', 'ready')
  } catch (error) {
    updateStatus(error.message || '加载失败', 'error')
  }
}

async function loadChapter(index, offset = 0) {
  if (index < 0 || index >= chapters.value.length) return
  stopSpeaking(true)
  chapterIndex.value = index
  const data = await api.chapter(props.bookId, index)
  chapter.value = data
  mediaSession?.updateTitles(book.value?.title || '', data.title || '')
  paragraphs.value = data.paragraphs || []
  const offsets = []
  let cursor = 0
  for (const paragraph of paragraphs.value) {
    offsets.push(cursor)
    cursor += paragraph.length + 2
  }
  paraOffsets.value = offsets
  joinedText.value = paragraphs.value.join('\n\n')
  paraRefs.value = []
  await nextTick()
  if (offset > 0) {
    scrollToOffset(offset, true)
    resumeOffset.value = offset
  } else {
    if (scrollEl.value) scrollEl.value.scrollTop = 0
    resumeOffset.value = 0
  }
}

function updateStatus(text, kind = 'info') {
  statusText.value = text
  void kind
}

// ---------------- 文本偏移 <-> DOM Range ----------------

function locateOffset(offset) {
  const offsets = paraOffsets.value
  let low = 0
  let high = offsets.length - 1
  let index = 0
  while (low <= high) {
    const mid = (low + high) >> 1
    if (offsets[mid] <= offset) {
      index = mid
      low = mid + 1
    } else {
      high = mid - 1
    }
  }
  return { index, local: Math.max(0, offset - offsets[index]) }
}

function rangeFromOffsets(start, length) {
  const body = bodyEl.value
  if (!body || !paraRefs.value.length) return null
  const first = locateOffset(start)
  const last = locateOffset(start + Math.max(0, length - 1))
  const firstEl = paraRefs.value[first.index]
  const lastEl = paraRefs.value[last.index]
  if (!firstEl || !lastEl) return null
  const firstNode = firstEl.firstChild
  const lastNode = lastEl.firstChild
  if (!firstNode || !lastNode) return null
  const range = document.createRange()
  range.setStart(firstNode, Math.min(first.local, firstNode.length))
  range.setEnd(lastNode, Math.min(last.local + 1, lastNode.length))
  return range
}

const supportsHighlights = typeof CSS !== 'undefined' && 'highlights' in CSS

function setHighlight(name, start, length) {
  if (!supportsHighlights) return
  if (length <= 0) {
    CSS.highlights.delete(name)
    return
  }
  const range = rangeFromOffsets(start, length)
  if (!range) {
    CSS.highlights.delete(name)
    return
  }
  CSS.highlights.set(name, new Highlight(range))
}

function clearHighlight(name) {
  if (supportsHighlights) CSS.highlights.delete(name)
}

function clearAllHighlights() {
  clearHighlight('reader-tracking')
  clearHighlight('reader-word')
}

function scrollToRange(range, force = false) {
  const scroller = scrollEl.value
  if (!scroller || !range) return
  const rect = range.getBoundingClientRect()
  const box = scroller.getBoundingClientRect()
  const top = rect.top - box.top + scroller.scrollTop
  const viewTop = scroller.scrollTop
  const viewHeight = scroller.clientHeight
  const safeTop = viewTop + viewHeight * 0.12
  const safeBottom = viewTop + viewHeight * 0.88
  if (!force && top >= safeTop && top <= safeBottom) return
  scroller.scrollTo({ top: Math.max(0, top - viewHeight * 0.35), behavior: force ? 'auto' : 'smooth' })
}

function scrollToOffset(offset, force = false) {
  const range = rangeFromOffsets(offset, 1)
  if (range) {
    nextTick(() => scrollToRange(range, force))
  }
}

// ---------------- 朗读 ----------------

let mediaSession = null

function isMobileDevice() {
  try {
    return (
      window.matchMedia?.('(pointer: coarse)').matches ||
      /Mobi|Android|iPhone|iPad|iPod/i.test(navigator.userAgent)
    )
  } catch {
    return false
  }
}

function setupMediaSession() {
  if (mediaSession) return mediaSession
  mediaSession = createMediaSession({
    bookTitle: book.value?.title || '',
    chapterTitle: chapter.value?.title || '',
  })
  // 锁屏 / 通知栏媒体按键：播放、暂停、暂停/继续、上一章/下一章、前后跳一段。
  mediaSession.setActionHandlers({
    play: () => {
      if (!playing.value) speakChapter('chapter')
      else if (paused.value) togglePause()
    },
    pause: () => {
      if (playing.value && !paused.value) togglePause()
    },
    stop: () => stopSpeaking(false),
    nexttrack: () => nextChapter(),
    previoustrack: () => prevChapter(),
    seekforward: () => engine?.skipChunk(1),
    seekbackward: () => engine?.skipChunk(-1),
  })
  mediaSession.updateLyric('')
  return mediaSession
}

function ensureEngine() {
  if (engine) return engine
  engine = new TtsEngine({
    mobile: isMobileDevice(),
    onPosition: handlePosition,
    onStatus: (text, kind, extra) => {
      if (kind === 'synth' && extra) {
        updateStatus(`正在合成 ${extra.done}/${extra.total}${extra.total > 200 ? '' : ''}`, 'synth')
        postPlaybackStatus('synth')
        startPlaybackHeartbeat()
      } else if (kind === 'needs-gesture') {
        needGesture.value = true
        updateStatus(text, 'needs-gesture')
        postPlaybackStatus('needs-gesture', {}, true)
        startPlaybackHeartbeat()
      } else if (kind === 'playing') {
        updateStatus(text, kind)
        postPlaybackStatus('playing', {}, true)
        startPlaybackHeartbeat()
        mediaSession?.setPlaybackState('playing')
      } else if (kind === 'buffering') {
        updateStatus(text, kind)
        postPlaybackStatus('buffering', {}, true)
        startPlaybackHeartbeat()
        mediaSession?.setPlaybackState('playing')
      } else if (kind === 'paused') {
        updateStatus(text, kind)
        postPlaybackStatus('paused', {}, true)
        mediaSession?.setPlaybackState('paused')
      } else {
        updateStatus(text, kind)
      }
    },
    onEnded: handleEnded,
    onNeedsGesture: () => {
      needGesture.value = true
      updateStatus('手机浏览器需要点一次才能播放：请点「▶ 点击播放」', 'needs-gesture')
      postPlaybackStatus('needs-gesture', {}, true)
      startPlaybackHeartbeat()
      mediaSession?.setPlaybackState('paused')
    },
    onStarted: () => {
      needGesture.value = false
      postPlaybackStatus('playing', {}, true)
      startPlaybackHeartbeat()
      mediaSession?.setPlaybackState('playing')
    },
    onError: (error) => {
      playing.value = false
      paused.value = false
      needGesture.value = false
      clearAllHighlights()
      updateStatus(error.message || '朗读失败', 'error')
      postPlaybackStatus('error', { error: error.message || '朗读失败' }, true)
      stopPlaybackHeartbeat()
      mediaSession?.setPlaybackState('none')
      mediaSession?.updateLyric('')
    },
  })
  // 便于自动化测试/排查：暴露引擎实例（只读用途）。
  if (typeof window !== 'undefined') window.__readerTts = engine
  return engine
}

/** 播放被移动浏览器拦截时，用这次点击同步启动已经合成好的音频。 */
function startPlaybackNow() {
  const tts = ensureEngine()
  if (tts.forcePlay()) {
    needGesture.value = false
    updateStatus('朗读中…', 'playing')
  } else {
    updateStatus('音频还在合成，请稍候…', 'synth')
  }
}

function currentVisibleRange() {
  const scroller = scrollEl.value
  if (!scroller) return { first: 0, last: Math.max(0, paragraphs.value.length - 1) }
  const box = scroller.getBoundingClientRect()
  let first = -1
  let last = -1
  paraRefs.value.forEach((element, index) => {
    if (!element) return
    const rect = element.getBoundingClientRect()
    if (rect.bottom >= box.top && rect.top <= box.bottom) {
      if (first < 0) first = index
      last = index
    }
  })
  if (first < 0) first = 0
  if (last < first) last = first
  return { first, last }
}

function pageEndOffset() {
  const { last } = currentVisibleRange()
  const paragraph = paragraphs.value[last] || ''
  return (paraOffsets.value[last] ?? 0) + paragraph.length
}

async function speakChapter(mode = 'chapter', overrideStart = null) {
  if (!chapter.value) return
  // 必须在用户点击的同一事件循环里“暖”音频，否则手机浏览器会拦截几秒后的 play()。
  const tts = ensureEngine()
  tts.beginGesture()
  try {
    busy.value = true
    lastMode.value = mode
    needGesture.value = false
    const startOffset =
      overrideStart ?? (mode === 'page' ? (paraOffsets.value[currentVisibleRange().first] ?? 0) : resumeOffset.value)
    const endOffset = mode === 'page' ? pageEndOffset() : null
    pageStartOffset.value = startOffset
    pageEndOffsetValue.value = endOffset
    const plan = await api.plan(props.bookId, chapterIndex.value, { startOffset })
    busy.value = false
    await nextTick()
    const provider = ttsConfig.value?.provider || 'mimo'
    playing.value = true
    paused.value = false
    tts.start({
      plan,
      voiceId: voiceId.value,
      provider,
      speed: speed.value,
      endOffset: endOffset ?? null,
      preSynthesizeAll: !!ttsConfig.value?.fullPreSynthesize && plan.chunks.length <= 40,
    })
    if (continuous.value && chapterIndex.value + 1 < chapters.value.length && provider === 'mimo' && !ttsConfig.value?.multiVoice) {
      tts.prefetchChapter(props.bookId, chapterIndex.value + 1, voiceId.value, provider)
    }
  } catch (error) {
    busy.value = false
    updateStatus(error.message || '合成失败', 'error')
  }
}

function handlePosition(position) {
  if (!position || position.start < 0) {
    clearAllHighlights()
    return
  }
  const { start, length, progress } = position
  resumeOffset.value = start
  lastReadingPosition = { start, length }
  if (trackText.value) {
    if (wordTrack.value) {
      const spoken = Math.max(1, Math.round(length * Math.min(1, Math.max(0, progress || 0))))
      setHighlight('reader-word', start, spoken)
      clearHighlight('reader-tracking')
    } else {
      setHighlight('reader-tracking', start, length)
      clearHighlight('reader-word')
    }
    const range = rangeFromOffsets(start, Math.max(1, length))
    if (range) scrollToRange(range)
  }
  // 当前朗读文字回报给桌面版（节流）。
  postPlaybackStatus(engine?.paused ? 'paused' : 'playing')
  // 锁屏 / 通知栏歌词：把当前句写进媒体标题，并同步播放进度。
  if (mediaSession) {
    mediaSession.updateLyric(currentReadingText())
    const result = engine?.results?.[engine.index]
    const duration = (result?.durationMs || 0) / 1000
    if (duration > 0) {
      mediaSession.setPositionState({
        duration,
        position: engine?.audio?.currentTime || 0,
        playbackRate: speed.value,
      })
    }
  }
  if (followRead.value && playing.value && Date.now() - lastFollowSave > 2000) {
    lastFollowSave = Date.now()
    saveProgress(start)
  }
}

async function saveProgress(offset) {
  if (offset === null || offset === undefined) return
  if (offset === lastSavedOffset) return
  lastSavedOffset = offset
  try {
    await api.saveProgress(props.bookId, { chapterIndex: chapterIndex.value, charOffset: Math.max(0, offset) })
  } catch {
    /* ignore */
  }
}

function togglePause() {
  const tts = ensureEngine()
  if (!playing.value) return
  if (paused.value) {
    paused.value = false
    tts.resume()
  } else {
    paused.value = true
    tts.pause()
  }
}

function stopSpeaking(silent = false) {
  needGesture.value = false
  if (engine) engine.stop()
  playing.value = false
  paused.value = false
  clearAllHighlights()
  stopPlaybackHeartbeat()
  postPlaybackStatus('stopped', { currentText: '' }, true)
  mediaSession?.setPlaybackState('none')
  mediaSession?.updateLyric('')
  if (!silent) {
    saveProgress(resumeOffset.value)
    updateStatus('已停止', 'stopped')
  }
}

async function handleEnded() {
  playing.value = false
  paused.value = false
  needGesture.value = false
  lastReadingPosition = { start: -1, length: 0 }
  stopPlaybackHeartbeat()
  postPlaybackStatus('stopped', { currentText: '' }, true)
  mediaSession?.setPlaybackState('none')
  saveProgress(resumeOffset.value)

  // 「朗读本页」：连续朗读开启时自动翻到下一页继续。
  if (lastMode.value === 'page' && continuous.value) {
    const end = pageEndOffsetValue.value ?? 0
    let nextIndex = -1
    for (let i = 0; i < paraOffsets.value.length; i += 1) {
      if (paraOffsets.value[i] >= end) {
        nextIndex = i
        break
      }
    }
    if (nextIndex >= 0) {
      const nextStart = paraOffsets.value[nextIndex]
      resumeOffset.value = nextStart
      updateStatus('继续下一页…', 'next')
      await nextTick()
      scrollToOffset(nextStart, true)
      await speakChapter('page', nextStart)
      return
    }
  }

  if (!continuous.value) {
    updateStatus('朗读完成', 'done')
    return
  }
  if (chapterIndex.value + 1 >= chapters.value.length) {
    updateStatus('全书朗读完成', 'done')
    return
  }
  updateStatus('继续下一章…', 'next')
  await loadChapter(chapterIndex.value + 1, 0)
  await nextTick()
  await speakChapter('chapter')
}

// ---------------- 章节 / 进度 ----------------

async function goChapter(index) {
  if (index < 0 || index >= chapters.value.length) return
  stopSpeaking(true)
  await loadChapter(index, 0)
  updateStatus(`已切换到 ${chapters.value[index]?.title || `第 ${index + 1} 章`}`, 'info')
}

async function nextChapter() {
  await goChapter(chapterIndex.value + 1)
}

async function prevChapter() {
  await goChapter(chapterIndex.value - 1)
}

function onScroll() {
  if (followRead.value && playing.value) return
  debouncedSaveViewport()
}

let saveTimer = null
function debouncedSaveViewport() {
  if (saveTimer) clearTimeout(saveTimer)
  saveTimer = setTimeout(() => {
    saveTimer = null
    const offset = currentViewportOffset()
    saveProgress(offset)
  }, 1200)
}

function currentViewportOffset() {
  const { first } = currentVisibleRange()
  return paraOffsets.value[first] ?? 0
}

// ---------------- 搜索 ----------------

function openSearch() {
  search.open = true
  search.query = ''
  search.results = []
  search.index = -1
}

let searchTimer = null
function onSearchInput() {
  if (searchTimer) clearTimeout(searchTimer)
  searchTimer = setTimeout(runSearch, 250)
}

async function runSearch() {
  const query = search.query.trim()
  if (!query) {
    search.results = []
    return
  }
  search.busy = true
  try {
    search.results = await api.search(props.bookId, query, 50)
    search.index = -1
  } catch (error) {
    search.results = []
    updateStatus(error.message || '搜索失败', 'error')
  } finally {
    search.busy = false
  }
}

async function jumpToSearchResult(result) {
  search.open = false
  search.index = search.results.indexOf(result)
  if (result.matchInTitle) {
    await jumpToChapterOffset(result.chapterIndex, 0, 0)
    updateStatus(`已跳到第 ${result.chapterIndex + 1} 章（标题命中）`, 'info')
    return
  }
  await jumpToChapterOffset(result.chapterIndex, result.charOffset, result.matchLength)
}

async function jumpToChapterOffset(index, offset, matchLength = 0) {
  if (index !== chapterIndex.value) {
    stopSpeaking(true)
    await loadChapter(index, 0)
    await nextTick()
  }
  scrollToOffset(offset, true)
  if (matchLength > 0) {
    setHighlight('reader-search', offset, matchLength)
    const range = rangeFromOffsets(offset, matchLength)
    if (range) scrollToRange(range, true)
    updateStatus('已定位到搜索结果', 'info')
  } else {
    clearHighlight('reader-search')
  }
}

async function moveSearchResult(delta) {
  if (!search.results.length) {
    updateStatus('没有搜索结果（先按 Ctrl+F 搜索）', 'info')
    return
  }
  search.index = (search.index + delta + search.results.length) % search.results.length
  const result = search.results[search.index]
  await jumpToChapterOffset(result.chapterIndex, result.charOffset, result.matchLength)
  updateStatus(`命中 ${search.index + 1}/${search.results.length}（F3 下一个，Shift+F3 上一个）`, 'info')
}

// ---------------- 书签 ----------------

async function openBookmarks() {
  bookmarks.open = true
  await loadBookmarks()
}

async function loadBookmarks() {
  bookmarks.busy = true
  try {
    bookmarks.items = await api.bookmarks(props.bookId)
  } catch (error) {
    updateStatus(error.message || '书签加载失败', 'error')
  } finally {
    bookmarks.busy = false
  }
}

async function addBookmarkAt(offset) {
  try {
    await api.addBookmark(props.bookId, {
      chapterIndex: chapterIndex.value,
      charOffset: Math.max(0, offset),
      note: '',
    })
    await loadBookmarks()
    updateStatus(`已添加书签（共 ${bookmarks.items.length} 条）`, 'info')
  } catch (error) {
    updateStatus(error.message || '添加书签失败', 'error')
  }
}

async function addCurrentBookmark() {
  await addBookmarkAt(resumeOffset.value || currentViewportOffset())
}

async function deleteBookmark(item) {
  try {
    await api.deleteBookmark(item.id)
    await loadBookmarks()
  } catch (error) {
    updateStatus(error.message || '删除书签失败', 'error')
  }
}

async function jumpToBookmark(item) {
  bookmarks.open = false
  await jumpToChapterOffset(item.chapterIndex, item.charOffset, 0)
  updateStatus('已跳到书签位置', 'info')
}

/** 点书签行跳转；点行内「删除」按钮不触发跳转。 */
function onBookmarkRowClick(event, item) {
  if (event.target && event.target.closest && event.target.closest('button')) {
    return
  }
  jumpToBookmark(item)
}

// ---------------- 目录 ----------------

async function jumpToToc(item) {
  tocOpen.value = false
  stopSpeaking(true)
  await jumpToChapterOffset(item.chapterIndex, item.charOffset || 0, 0)
}

// ---------------- 排版 ----------------

function openTypography() {
  typoOriginal.value = { ...settings }
  typo.draft = { ...settings, fontSize: settings.fontSize }
  typo.open = true
}

function cancelTypography() {
  if (typoOriginal.value) Object.assign(settings, typoOriginal.value)
  typo.open = false
}

async function saveTypography() {
  Object.assign(settings, typo.draft)
  await api.saveReaderSettings({ ...settings }).catch(() => {})
  updateStatus('排版设置已保存', 'info')
}

function previewTypography() {
  if (typo.draft) Object.assign(settings, typo.draft)
}

// ---------------- 朗读设置 ----------------

function openTtsSettings() {
  ttsDialog.draft = { ...(ttsConfig.value || {}) }
  ttsDialog.keyInput = ''
  ttsDialog.roleKeyInput = ''
  ttsDialog.open = true
}

async function saveTtsSettings() {
  const draft = ttsDialog.draft || {}
  const payload = {
    provider: draft.provider,
    mimoBaseUrl: draft.mimoBaseUrl,
    mimoModel: draft.mimoModel,
    mimoVoice: draft.mimoVoice,
    multiVoice: draft.provider === 'mimo' ? !!draft.multiVoice : false,
    roleApiBaseUrl: draft.roleApiBaseUrl,
    roleApiModel: draft.roleApiModel,
    fullPreSynthesize: !!draft.fullPreSynthesize,
  }
  if (ttsDialog.keyInput) payload.mimoApiKey = ttsDialog.keyInput
  if (ttsDialog.roleKeyInput) payload.roleApiKey = ttsDialog.roleKeyInput
  try {
    ttsConfig.value = await api.saveTtsSettings(payload)
    voices.value = await api.voices()
    voiceId.value = ttsConfig.value?.defaultVoiceId || voiceId.value
    updateStatus('朗读设置已保存', 'info')
  } catch (error) {
    updateStatus(error.message || '保存朗读设置失败', 'error')
  }
}

function onVoiceChanged() {
  if (playing.value) {
    const offset = resumeOffset.value
    stopSpeaking(true)
    resumeOffset.value = offset
    speakChapter('chapter')
  }
}

function onSpeedInput(event) {
  speed.value = Number(event.target.value)
  if (engine) engine.setSpeed(speed.value)
}

function toggleFollow() {
  settings.followTts = followRead.value
  api.saveReaderSettings({ ...settings }).catch(() => {})
}

function toggleWordTrack() {
  settings.wordTracking = wordTrack.value
  api.saveReaderSettings({ ...settings }).catch(() => {})
  if (!wordTrack.value) clearHighlight('reader-word')
}

// ---------------- 右键菜单 / 键盘 ----------------

function onParagraphContext(event, index) {
  showContextMenu(event.clientX, event.clientY, index)
}

/** 统一显示段落菜单，并保证不超出视口（移动端长按/右侧边缘也能完整显示）。 */
let suppressDocumentClickUntil = 0

function showContextMenu(clientX, clientY, index, fromLongPress = false) {
  const width = 190
  const height = 140
  ctx.x = Math.max(6, Math.min(clientX, window.innerWidth - width - 8))
  ctx.y = Math.max(6, Math.min(clientY, window.innerHeight - height - 8))
  ctx.index = index
  ctx.show = true
  if (fromLongPress) {
    // 长按抬起后浏览器还会补一个 click，避免菜单刚出现就被 document 点击关闭。
    suppressDocumentClickUntil = Date.now() + 500
  }
}

let longPressTimer = null
let longPressOrigin = null

function onParagraphTouchStart(event, index) {
  onParagraphTouchEnd()
  const touch = event.touches?.[0]
  if (!touch) return
  longPressOrigin = { x: touch.clientX, y: touch.clientY, index }
  longPressTimer = setTimeout(() => {
    longPressTimer = null
    if (!longPressOrigin) return
    showContextMenu(longPressOrigin.x, longPressOrigin.y, longPressOrigin.index, true)
    longPressOrigin = null
    // 长按触发菜单后给一点触感反馈
    if (navigator.vibrate) {
      try {
        navigator.vibrate(15)
      } catch {
        /* ignore */
      }
    }
  }, 500)
}

function onParagraphTouchMove(event) {
  if (!longPressOrigin) return
  const touch = event.touches?.[0]
  if (!touch) return
  if (
    Math.abs(touch.clientX - longPressOrigin.x) > 10 ||
    Math.abs(touch.clientY - longPressOrigin.y) > 10
  ) {
    onParagraphTouchEnd()
  }
}

function onParagraphTouchEnd() {
  if (longPressTimer) {
    clearTimeout(longPressTimer)
    longPressTimer = null
  }
  longPressOrigin = null
}

function closeMobileMenu(action) {
  mobileMenuOpen.value = false
  if (typeof action === 'function') action()
}

async function speakFromContext() {
  const start = paraOffsets.value[ctx.index] ?? 0
  ctx.show = false
  stopSpeaking(true)
  resumeOffset.value = start
  await speakChapter('chapter')
}

async function bookmarkFromContext() {
  const offset = paraOffsets.value[ctx.index] ?? 0
  ctx.show = false
  await addBookmarkAt(offset)
}

async function copyFromContext() {
  const text = paragraphs.value[ctx.index] || ''
  ctx.show = false
  try {
    await navigator.clipboard.writeText(text)
    updateStatus('已复制本段到剪贴板', 'info')
  } catch {
    updateStatus('复制失败（浏览器需要剪贴板权限）', 'error')
  }
}

function closeContext() {
  ctx.show = false
}

function onKeyDown(event) {
  if (event.key === 'Escape') {
    if (ctx.show) return closeContext()
    if (mobileMenuOpen.value) return (mobileMenuOpen.value = false)
    if (tocOpen.value) return (tocOpen.value = false)
    if (search.open) return (search.open = false)
    if (bookmarks.open) return (bookmarks.open = false)
    if (typo.open) return
    if (CSS?.highlights) {
      clearHighlight('reader-search')
      return
    }
  }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'f') {
    event.preventDefault()
    openSearch()
    return
  }
  if (event.key === 'F3') {
    event.preventDefault()
    moveSearchResult(event.shiftKey ? -1 : 1)
    return
  }
  if (event.code === 'Space' && playing.value) {
    event.preventDefault()
    togglePause()
    return
  }
  const scroller = scrollEl.value
  if (!scroller) return
  if (event.key === 'ArrowRight' || event.key === 'PageDown') {
    scroller.scrollBy({ top: scroller.clientHeight * 0.85, behavior: 'smooth' })
  } else if (event.key === 'ArrowLeft' || event.key === 'PageUp') {
    scroller.scrollBy({ top: -scroller.clientHeight * 0.85, behavior: 'smooth' })
  }
}

/** 移动端 Safari/Chrome 的自动播放限制：在首次用户触摸时解锁音频元素。 */
let audioUnlocked = false

function unlockAudioOnce() {
  if (audioUnlocked) return
  audioUnlocked = true
  try {
    const Context = window.AudioContext || window.webkitAudioContext
    if (Context) {
      const context = new Context()
      context.resume().catch(() => {})
    }
    // 用静音 WAV 占住音频会话（同一次手势内同步调用）。
    ensureEngine().beginGesture()
  } catch {
    /* 解锁失败不影响后续尝试 */
  }
}

function onDocumentClick(event) {
  if (Date.now() < suppressDocumentClickUntil) return
  closeContext()
  // 点顶栏（含移动端菜单按钮/菜单项）时不自动收起菜单：
  // 组件事件上的 .stop 只影响 Vue 事件，浏览器原生 click 仍会冒泡到 document。
  if (event?.target?.closest?.('.reader-topbar')) return
  mobileMenuOpen.value = false
}

onMounted(async () => {
  document.addEventListener('click', onDocumentClick)
  document.addEventListener('pointerdown', unlockAudioOnce, { once: true, capture: true })
  window.addEventListener('keydown', onKeyDown)
  window.addEventListener('pagehide', onPageHide)
  // 自动化测试/排查用的最小调试钩子（只影响本地 UI 状态）。
  if (typeof window !== 'undefined') {
    window.__readerDebug = {
      setWordTrack(value) {
        wordTrack.value = !!value
        settings.wordTracking = !!value
        api.saveReaderSettings({ ...settings }).catch(() => {})
      },
      setTrackText(value) {
        trackText.value = !!value
      },
      isMobileLayout() {
        return window.matchMedia('(max-width: 760px)').matches
      },
    }
  }
  await loadAll()
  setupMediaSession()
})

watch(
  () => typo.draft,
  () => {
    if (typo.open && typo.draft) Object.assign(settings, typo.draft)
  },
  { deep: true },
)

onBeforeUnmount(() => {
  document.removeEventListener('click', onDocumentClick)
  document.removeEventListener('pointerdown', unlockAudioOnce, true)
  window.removeEventListener('keydown', onKeyDown)
  window.removeEventListener('pagehide', onPageHide)
  if (engine) engine.stop()
  if (saveTimer) clearTimeout(saveTimer)
  stopPlaybackHeartbeat()
  postPlaybackStatus('stopped', { currentText: '' }, true)
  if (mediaSession) {
    mediaSession.destroy()
    mediaSession = null
  }
  saveProgress(resumeOffset.value)
})

defineExpose({})
</script>

<template>
  <div class="reader" :class="themeClass" :style="readerStyle">
    <div class="reader-topbar">
      <Button Content="← 书架" @Click="$emit('back')" />
      <div class="reader-title-wrap">
        <div class="reader-book-title">{{ book?.title || '加载中…' }}</div>
        <div class="reader-chapter-title">
          {{ chapter?.title || '' }} · 第 {{ chapterIndex + 1 }}/{{ chapters.length }} 章
        </div>
      </div>
      <div class="reader-toolbar desktop-only">
        <Button :Content="'搜索'" @Click="openSearch" />
        <Button :Content="'书签'" @Click="openBookmarks" />
        <Button :Content="'排版'" @Click="openTypography" />
        <Button :Content="'朗读设置'" @Click="openTtsSettings" />
        <Button :Content="'目录'" @Click="tocOpen = true" />
      </div>
      <Button class="mobile-only" :Content="'☰ 菜单'" @Click="mobileMenuOpen = !mobileMenuOpen" />
      <div v-if="mobileMenuOpen" class="mobile-menu" @click.stop>
        <div class="item" @click="closeMobileMenu(openSearch)">搜索</div>
        <div class="item" @click="closeMobileMenu(openBookmarks)">书签</div>
        <div class="item" @click="closeMobileMenu(openTypography)">排版</div>
        <div class="item" @click="closeMobileMenu(openTtsSettings)">朗读设置</div>
        <div class="item" @click="closeMobileMenu(() => (tocOpen = true))">目录</div>
        <div class="item" @click="closeMobileMenu(() => (ttsExpanded = !ttsExpanded))">
          {{ ttsExpanded ? '收起朗读选项' : '展开朗读选项' }}
        </div>
      </div>
    </div>

    <div class="reader-ttsbar">
      <Button :Content="'朗读本页'" :IsEnabled="!busy" @Click="speakChapter('page')" />
      <Button :Content="'朗读本章'" :IsEnabled="!busy" @Click="speakChapter('chapter')" />
      <Button :Content="paused ? '继续' : '暂停'" :IsEnabled="playing" @Click="togglePause" />
      <Button :Content="'停止'" :IsEnabled="playing" @Click="stopSpeaking(false)" />
      <Button
        v-if="needGesture"
        class="need-gesture-btn"
        :Content="'▶ 点击播放'"
        @Click="startPlaybackNow"
      />
      <Button class="mobile-only" :Content="ttsExpanded ? '收起' : '更多'" @Click="ttsExpanded = !ttsExpanded" />
      <div class="tts-advanced" :class="{ expanded: ttsExpanded }">
        <span class="label">朗读</span>
        <select v-model="voiceId" class="win-select" style="max-width: 270px" @change="onVoiceChanged">
          <option v-for="voice in voiceOptions" :key="voice.id" :value="voice.id">
            {{ voice.displayName }}
          </option>
        </select>
        <span class="label">语速</span>
        <input class="win-slider" type="range" min="0.6" max="1.8" step="0.1" v-model.number="speed" @input="onSpeedInput" />
        <span class="speed-value">{{ speed.toFixed(1) }}×</span>
        <CheckBox :Content="'连续朗读'" v-model:IsChecked="continuous" />
        <CheckBox :Content="'文字跟踪'" v-model:IsChecked="trackText" />
        <CheckBox :Content="'逐字'" v-model:IsChecked="wordTrack" @update:IsChecked="toggleWordTrack" />
        <CheckBox :Content="'跟读'" v-model:IsChecked="followRead" @update:IsChecked="toggleFollow" />
      </div>
    </div>

    <div class="reader-content-wrap">
      <div ref="scrollEl" class="reader-scroll" @scroll="onScroll">
        <div ref="bodyEl" class="reader-body" :style="bodyStyle">
          <p
            v-for="(paragraph, index) in paragraphs"
            :key="index"
            :ref="(element) => (paraRefs[index] = element)"
            @contextmenu.prevent="onParagraphContext($event, index)"
            @touchstart.passive="onParagraphTouchStart($event, index)"
            @touchmove.passive="onParagraphTouchMove"
            @touchend="onParagraphTouchEnd"
            @touchcancel="onParagraphTouchEnd"
          >
            {{ paragraph }}
          </p>
        </div>
      </div>

      <div v-if="tocOpen" class="toc-overlay" @click="tocOpen = false"></div>
      <aside v-if="tocOpen" class="toc-pane">
        <h3>目录</h3>
        <div class="toc-list">
          <div
            v-for="(item, index) in toc"
            :key="index"
            class="toc-item"
            :class="{ anchor: item.isAnchor }"
            @click="jumpToToc(item)"
          >
            {{ item.displayLabel }}
          </div>
        </div>
        <Button :Content="'关闭目录'" @Click="tocOpen = false" style="margin-top: 10px" />
      </aside>

      <div v-if="ctx.show" class="context-menu" :style="{ left: ctx.x + 'px', top: ctx.y + 'px' }" @click.stop>
        <div class="item" @click="speakFromContext">从这里开始朗读</div>
        <div class="item" @click="bookmarkFromContext">在本段添加书签</div>
        <div class="item" @click="copyFromContext">复制本段</div>
      </div>
    </div>

    <div class="reader-footer">
      <Button :Content="'上一章'" :IsEnabled="chapterIndex > 0" @Click="prevChapter" />
      <div class="reader-status">{{ statusText }}</div>
      <Button :Content="'下一章'" :IsEnabled="chapterIndex < chapters.length - 1" @Click="nextChapter" />
    </div>

    <!-- 搜索 -->
    <div v-if="search.open" class="modal-overlay" @click.self="search.open = false">
      <div class="modal">
        <div class="modal-title">书内搜索</div>
        <TextBox
          :Text="search.query"
          PlaceholderText="输入关键词，搜索全书正文"
          @update:Text="(value) => { search.query = value; onSearchInput() }"
        />
        <div class="dialog-hint">
          {{ search.busy ? '搜索中…' : search.results.length ? `找到 ${search.results.length} 条结果` : '输入关键词后自动搜索；点击结果跳转并高亮' }}
        </div>
        <div class="modal-list">
          <div
            v-for="(result, index) in search.results"
            :key="index"
            class="list-row"
            @click="jumpToSearchResult(result)"
          >
            <div class="meta">
              <div class="name">第 {{ result.chapterIndex + 1 }} 章 · {{ result.chapterTitle }}</div>
              <div class="sub">{{ result.snippet }}</div>
            </div>
          </div>
        </div>
        <div class="modal-actions">
          <Button :Content="'关闭'" @Click="search.open = false" />
        </div>
      </div>
    </div>

    <!-- 书签 -->
    <div v-if="bookmarks.open" class="modal-overlay" @click.self="bookmarks.open = false">
      <div class="modal">
        <div class="modal-title">书签</div>
        <div class="dialog-hint">
          {{ bookmarks.items.length ? `共 ${bookmarks.items.length} 条书签` : '还没有书签，点“添加当前位置”或右键段落添加' }}
        </div>
        <div class="modal-list">
          <div v-for="item in bookmarks.items" :key="item.id" class="list-row" @click="onBookmarkRowClick($event, item)">
            <div class="meta">
              <div class="name">第 {{ item.chapterIndex + 1 }} 章 · {{ item.chapterTitle }}</div>
              <div class="sub">{{ item.createdAt }} · 位置 {{ item.charOffset }}{{ item.note ? ' · ' + item.note : '' }}</div>
            </div>
            <Button :Content="'删除'" @Click="deleteBookmark(item)" />
          </div>
        </div>
        <div class="modal-actions">
          <Button :Content="'添加当前位置'" @Click="addCurrentBookmark" />
          <Button :Content="'关闭'" @Click="bookmarks.open = false" />
        </div>
      </div>
    </div>

    <!-- 排版 -->
    <div v-if="typo.open" class="modal-overlay" @click.self="typo.open = false">
      <div class="modal">
        <div class="modal-title">排版设置</div>
        <div class="dialog-form">
          <div class="dialog-row">
            <span class="label">字体</span>
            <select v-model="typo.draft.fontFamily" class="win-select grow">
              <option value="Microsoft YaHei UI">微软雅黑</option>
              <option value="SimSun, 宋体">宋体</option>
              <option value="SimHei, 黑体">黑体</option>
              <option value="KaiTi, 楷体">楷体</option>
              <option value="Segoe UI, sans-serif">Segoe UI</option>
            </select>
          </div>
          <div class="dialog-row">
            <span class="label">字号</span>
            <input class="win-slider grow" type="range" min="14" max="32" step="1" v-model.number="typo.draft.fontSize" />
            <span>{{ typo.draft.fontSize }} px</span>
          </div>
          <div class="dialog-row">
            <span class="label">行距</span>
            <input
              class="win-slider grow"
              type="range"
              min="1.3"
              max="2.4"
              step="0.1"
              :value="typo.draft.lineHeight / typo.draft.fontSize"
              @input="(event) => (typo.draft.lineHeight = Math.round(typo.draft.fontSize * Number(event.target.value) * 10) / 10)"
            />
            <span>{{ (typo.draft.lineHeight / typo.draft.fontSize).toFixed(1) }} 倍</span>
          </div>
          <div class="dialog-row">
            <span class="label">页边距</span>
            <input class="win-slider grow" type="range" min="0" max="160" step="8" v-model.number="typo.draft.margin" />
            <span>{{ typo.draft.margin }} px</span>
          </div>
          <div class="dialog-row">
            <span class="label">主题</span>
            <select v-model="typo.draft.theme" class="win-select grow">
              <option value="dark">深色</option>
              <option value="light">浅色</option>
              <option value="sepia">护眼</option>
            </select>
          </div>
        </div>
        <div class="modal-actions">
          <Button :Content="'保存'" @Click="saveTypography().then(() => (typo.open = false))" />
          <Button :Content="'取消'" @Click="cancelTypography" />
        </div>
      </div>
    </div>

    <!-- 朗读设置 -->
    <div v-if="ttsDialog.open" class="modal-overlay" @click.self="ttsDialog.open = false">
      <div class="modal wide">
        <div class="modal-title">朗读设置</div>
        <div class="dialog-form">
          <div class="dialog-row">
            <span class="label">通道</span>
            <select v-model="ttsDialog.draft.provider" class="win-select grow">
              <option value="mimo">小米 MiMo（在线）</option>
              <option value="piper">Piper（离线）</option>
            </select>
          </div>
          <div v-if="ttsDialog.draft.provider === 'mimo'" class="dialog-form">
            <div class="dialog-row">
              <span class="label">API Key</span>
              <PasswordBox
                class="grow"
                :Password="ttsDialog.keyInput"
                :PlaceholderText="ttsConfig?.mimoApiKeySet ? '已配置；留空保持不变' : '填入 MiMo API Key'"
                @update:Password="(value) => (ttsDialog.keyInput = value)"
              />
            </div>
            <div class="dialog-row">
              <span class="label">Base URL</span>
              <TextBox
                class="grow"
                :Text="ttsDialog.draft.mimoBaseUrl"
                @update:Text="(value) => (ttsDialog.draft.mimoBaseUrl = value)"
              />
            </div>
            <div class="dialog-row">
              <span class="label">模型</span>
              <TextBox
                class="grow"
                :Text="ttsDialog.draft.mimoModel"
                @update:Text="(value) => (ttsDialog.draft.mimoModel = value)"
              />
            </div>
            <div class="dialog-row">
              <span class="label">音色</span>
              <select v-model="ttsDialog.draft.mimoVoice" class="win-select grow">
                <option v-for="voice in mimoVoiceOptions" :key="voice.id" :value="voice.id">
                  {{ voice.displayName }}
                </option>
              </select>
            </div>
            <CheckBox :Content="'多音色（AI 分角色：旁白/男/女）'" v-model:IsChecked="ttsDialog.draft.multiVoice" />
            <TextBox
              PlaceholderText="第三方角色分析 API Base URL（OpenAI 兼容，可留空）"
              :Text="ttsDialog.draft.roleApiBaseUrl"
              @update:Text="(value) => (ttsDialog.draft.roleApiBaseUrl = value)"
            />
            <TextBox
              PlaceholderText="角色分析模型，例如 gpt-4o-mini"
              :Text="ttsDialog.draft.roleApiModel"
              @update:Text="(value) => (ttsDialog.draft.roleApiModel = value)"
            />
            <PasswordBox
              :Password="ttsDialog.roleKeyInput"
              :PlaceholderText="ttsConfig?.roleApiKeySet ? '已配置；留空保持不变' : '第三方角色分析 API Key'"
              @update:Password="(value) => (ttsDialog.roleKeyInput = value)"
            />
            <div class="dialog-hint">
              第三方接口需兼容 POST BaseUrl/chat/completions，使用 Authorization: Bearer &lt;Key&gt;。
              优先级：第三方 API &gt; MiMo 文本模型 &gt; 规则判断。
            </div>
          </div>
          <CheckBox :Content="'完整预合成（短页/短章先合成完再播放）'" v-model:IsChecked="ttsDialog.draft.fullPreSynthesize" />
          <div class="dialog-hint">API Key 采用 Windows DPAPI 加密保存在本机数据库，不会回显明文。</div>
        </div>
        <div class="modal-actions">
          <Button :Content="'保存'" @Click="saveTtsSettings().then(() => (ttsDialog.open = false))" />
          <Button :Content="'取消'" @Click="ttsDialog.open = false" />
        </div>
      </div>
    </div>
  </div>
</template>
