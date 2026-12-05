// 锁屏 / 通知栏媒体信息（锁屏歌词）：
// - 浏览器里唯一的系统媒体入口是 Media Session API：`navigator.mediaSession.metadata`。
//   iOS 锁屏/控制中心会把 `title` 当歌名显示，Android 通知栏/锁屏媒体控件也显示 title/artist/album。
//   因此这里把「当前正在朗读的句子」写进 title，实现“改歌名当歌词”的效果。
// - 同时同步 play/pause/next/prev 系统按键、播放位置（进度条）。
// - 不支持 Media Session 的旧浏览器：退化为更新 document.title（部分移动浏览器锁屏仍会显示）。

export function createMediaSession({ bookTitle = '', chapterTitle = '', artwork = [] } = {}) {
  let currentBook = bookTitle
  let currentChapter = chapterTitle
  const supported =
    typeof navigator !== 'undefined' &&
    'mediaSession' in navigator &&
    typeof window !== 'undefined' &&
    'MediaMetadata' in window
  const originalTitle = typeof document !== 'undefined' ? document.title : ''
  let lastLyric = ''
  let playing = false

  const icons = (artwork.length > 0
    ? artwork
    : [
        { src: '/icon-192.png', sizes: '192x192', type: 'image/png' },
        { src: '/icon-maskable-512.png', sizes: '512x512', type: 'image/png' },
      ])

  function updateLyric(text) {
    const lyric = (text || '').replace(/\s+/g, ' ').trim()
    if (lyric === lastLyric) return
    lastLyric = lyric
    const title = lyric.length > 0 ? lyric : (playing ? currentChapter || currentBook : currentBook)
    if (supported) {
      try {
        navigator.mediaSession.metadata = new window.MediaMetadata({
          title: title || '拾页阅读',
          artist: currentChapter || currentBook || '拾页阅读',
          album: currentBook || '拾页阅读',
          artwork: icons,
        })
      } catch {
        /* 元数据设置失败不影响朗读 */
      }
    }
    // 兜底：部分手机浏览器锁屏会显示网页标题。
    if (typeof document !== 'undefined') {
      document.title = lyric.length > 0 ? `▶ ${lyric}` : originalTitle || '拾页阅读 · Web'
    }
  }

  function setPlaybackState(state) {
    playing = state === 'playing'
    if (!supported) return
    try {
      navigator.mediaSession.playbackState = state
    } catch {
      /* ignore */
    }
    if (state === 'none') {
      updateDocumentTitle(originalTitle)
    }
  }

  function updateDocumentTitle(title) {
    if (typeof document !== 'undefined' && title) {
      document.title = title
    }
  }

  function setPositionState({ duration, position, playbackRate = 1 }) {
    if (!supported || !isFinite(duration) || duration <= 0) return
    try {
      navigator.mediaSession.setPositionState({
        duration: Math.max(0.1, duration),
        position: Math.min(Math.max(0, position || 0), Math.max(0, duration - 0.05)),
        playbackRate: playbackRate || 1,
      })
    } catch {
      /* 位置状态失败可忽略 */
    }
  }

  function setActionHandlers(handlers = {}) {
    if (!supported) return
    const actions = [
      'play',
      'pause',
      'stop',
      'nexttrack',
      'previoustrack',
      'seekforward',
      'seekbackward',
    ]
    for (const action of actions) {
      const handler = handlers[action]
      try {
        navigator.mediaSession.setActionHandler(action, handler ? () => handler() : null)
      } catch {
        /* 某些浏览器不支持个别 action */
      }
    }
  }

  function updateTitles(nextBook, nextChapter) {
    currentBook = nextBook || currentBook
    currentChapter = nextChapter || ''
    updateLyric(lastLyric)
  }

  function destroy() {
    if (supported) {
      try {
        navigator.mediaSession.playbackState = 'none'
      } catch {
        /* ignore */
      }
    }
    updateDocumentTitle(originalTitle)
  }

  return { supported, updateLyric, updateTitles, setPlaybackState, setPositionState, setActionHandlers, destroy }
}
