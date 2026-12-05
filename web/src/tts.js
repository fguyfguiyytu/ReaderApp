// 浏览器端朗读引擎（与桌面版行为对齐）：
// - 服务端返回“合成块”（chunks）计划，引擎按 3 个一批调用 /api/tts 合成并播放；
// - 起始缓冲：MiMo 20 秒、Piper 8 秒（避免“听一会停一会”）；
// - 播放使用一个 <audio>，按块顺序播放；句内进度由 currentTime/duration 换算，驱动高亮/逐字；
// - 暂停/继续只控制 audio，不会因为后台补合成而自动恢复（与桌面版修复一致）；
// - 移动端：合成是异步的，很多手机浏览器会拦截“非点击触发的 play()”。
//   这里在点击朗读时先用静音 WAV 占住 audio 会话，播放被拦截时通过 onNeedsGesture
//   让界面显示「▶ 点击播放」，由用户手势同步触发真正的播放；
// - 可预取下一章（把 WAV 写进服务端缓存，真正切换时几乎无等待）。

import { api } from './api'

const MIMO_BUFFER_MS = 20000
const PIPER_BUFFER_MS = 8000
const SYNTH_BATCH = 6

// 0.05 秒静音 WAV（8000Hz 16bit 单声道），用于移动端音频会话“解锁/保温”。
export const SILENT_WAV =
  'data:audio/wav;base64,UklGRkQDAABXQVZFZm10IBAAAAABAAEAQB8AAIA+AAACABAAZGF0YSADAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=='

function mediaErrorMessage(code) {
  switch (code) {
    case 1:
      return '播放被中断'
    case 2:
      return '网络错误：音频下载失败（请确认手机与电脑在同一网络、服务未被关闭）'
    case 3:
      return '音频解码失败'
    case 4:
      return '格式不支持：手机浏览器拒绝播放该 WAV 音频'
    default:
      return '未知媒体错误'
  }
}

export class TtsEngine {
  constructor({ onPosition, onStatus, onEnded, onError, onNeedsGesture, onStarted, mobile = false } = {}) {
    this.onPosition = onPosition || (() => {})
    this.onStatus = onStatus || (() => {})
    this.onEnded = onEnded || (() => {})
    this.onError = onError || (() => {})
    this.onNeedsGesture = onNeedsGesture || (() => {})
    this.onStarted = onStarted || (() => {})
    this.audio = null
    this.preloadAudio = null
    this.mobile = mobile
    this.buffering = false
    this.generation = 0
    this.playing = false
    this.paused = false
    this.stopped = true
    this.audioWarmed = false
    this.needsGesture = false
    this.lastMediaError = null
  }

  /** 给任意 <audio> 元素挂上统一的事件处理（预加载元素切换成主播放元素后也必须有 ended）。 */
  attachAudioHandlers(audio) {
    audio.preload = 'auto'
    audio.setAttribute('playsinline', '')
    audio.style.display = 'none'
    if (typeof document !== 'undefined' && document.body) {
      document.body.appendChild(audio)
    }
    audio.addEventListener('ended', () => this.handleChunkEnded())
    audio.addEventListener('error', () => {
      if (this.stopped) return
      if (audio.src.startsWith('data:')) return
      const code = audio.error?.code ?? 0
      this.lastMediaError = { code, message: mediaErrorMessage(code) }
      this.onError(new Error(`播放失败：${mediaErrorMessage(code)}（媒体错误码 ${code}）`))
    })
    return audio
  }

  ensureAudio() {
    if (!this.audio) {
      this.audio = this.attachAudioHandlers(new Audio())
    }
    return this.audio
  }

  /** 预加载下一块的音频，减少块与块之间的空档。 */
  ensurePreloadAudio() {
    if (!this.preloadAudio) {
      this.preloadAudio = this.attachAudioHandlers(new Audio())
    }
    return this.preloadAudio
  }

  primeNext() {
    const next = this.results?.[this.index + 1]
    if (!next) return
    const audio = this.ensurePreloadAudio()
    const absolute = new URL(next.url, location.href).href
    if (audio.src !== absolute) {
      try {
        audio.src = next.url
        audio.load()
      } catch {
        /* ignore */
      }
    }
  }

  /** 用预加载好的下一块直接播放（避免重新加载/解码的停顿）。 */
  playPreloaded(generation) {
    const next = this.results?.[this.index]
    if (!next || !this.preloadAudio) return false
    const absolute = new URL(next.url, location.href).href
    if (this.preloadAudio.src !== absolute) return false
    const old = this.audio
    this.audio = this.preloadAudio
    this.preloadAudio = old
    if (old) {
      try {
        old.pause()
        old.removeAttribute('src')
        old.load()
      } catch {
        /* ignore */
      }
    }
    const audio = this.ensureAudio()
    audio.loop = false
    audio.playbackRate = this.speed
    try {
      audio.currentTime = 0
    } catch {
      /* ignore */
    }
    this.stopWarmAudio()
    this.buffering = false
    this.startTracking(generation)
    const playPromise = audio.play()
    if (playPromise && playPromise.catch) {
      playPromise
        .then(() => this.handlePlayStarted(generation))
        .catch((error) => this.handlePlayError(error, generation))
    } else {
      this.handlePlayStarted(generation)
    }
    const chunk = this.chunks[this.index]
    this.onPosition({
      start: chunk?.segments[0]?.start ?? 0,
      length: chunk?.segments[0]?.length ?? 0,
      progress: 0,
      chunkIndex: this.index,
    })
    this.onStatus('朗读中…', 'playing')
    this.primeNext()
    return true
  }

  get targetBufferMs() {
    // 手机端网络/解码更容易抖动，缓冲目标加大，减少朗读中途“停一会”。
    if (this.mobile) {
      return this.provider === 'piper' ? 20000 : 35000
    }
    return this.provider === 'piper' ? PIPER_BUFFER_MS : MIMO_BUFFER_MS
  }

  get speed() {
    return this.playbackRate || 1
  }

  /**
   * 在用户点击的同一个事件循环里调用：用静音 WAV 占住音频会话，
   * 这样几秒后合成完成时再 play() 不容易被移动浏览器拦截。
   */
  beginGesture() {
    const audio = this.ensureAudio()
    if (!this.stopped && audio.src && !audio.src.startsWith('data:')) {
      // 已经在播放真实音频（例如暂停后继续），无需保温。
      return
    }
    try {
      if (!this.audioWarmed) {
        this.audioWarmed = true
        audio.loop = true
        audio.src = SILENT_WAV
      }
      const promise = audio.play()
      if (promise && promise.catch) promise.catch(() => {})
    } catch {
      /* 忽略：真实播放时还有一次点击重试机会 */
    }
  }

  stopWarmAudio() {
    if (!this.audioWarmed || !this.audio) return
    this.audio.loop = false
    this.audioWarmed = false
  }

  /**
   * 开始朗读。
   * @param {object} opts
   * @param {object} opts.plan 服务端 plan（chunks/segments）
   * @param {string} opts.voiceId 旁白音色
   * @param {string} opts.provider 'mimo' | 'piper'
   * @param {number} opts.speed 播放倍率
   * @param {number} [opts.endOffset] 只播放到该字符位置（朗读本页用）
   */
  async start({ plan, voiceId, provider, speed = 1, endOffset = null, preSynthesizeAll = false }) {
    const wasWarmed = this.audioWarmed
    this.stop(false)
    const generation = ++this.generation
    this.provider = provider
    this.voiceId = voiceId
    this.playbackRate = speed
    this.preSynthesizeAll = !!preSynthesizeAll
    this.stopped = false
    this.paused = false
    this.playing = false
    this.needsGesture = false
    this.audioWarmed = wasWarmed

    const allChunks = plan?.chunks || []
    const chunks = []
    for (const chunk of allChunks) {
      if (endOffset != null && chunk.segments.length > 0) {
        const last = chunk.segments[chunk.segments.length - 1]
        if (last.start >= endOffset) break
      }
      chunks.push(chunk)
    }
    if (chunks.length === 0) {
      this.onEnded()
      return
    }

    this.chunks = chunks
    this.results = new Array(chunks.length).fill(null)
    this.index = 0
    this.nextToSynthesize = 0
    this.synthFailed = false
    this.onStatus('正在合成…', 'synth')

    const audio = this.ensureAudio()
    audio.playbackRate = speed
    if (!this.audioWarmed) {
      // 没有经过点击（例如桌面快捷键触发）时也尝试保温，失败不影响后续。
      this.beginGesture()
    }
    this.fillLoop(generation).catch((error) => {
      if (generation === this.generation && !this.stopped) {
        this.onError(error)
      }
    })
  }

  bufferedMsFrom(startIndex) {
    let total = 0
    for (let i = startIndex; i < this.chunks.length; i += 1) {
      const result = this.results[i]
      if (!result) break
      total += result.durationMs || 0
    }
    return total
  }

  async fillLoop(generation) {
    while (!this.stopped && generation === this.generation) {
      if (this.nextToSynthesize >= this.chunks.length) break
      const remaining = this.bufferedMsFrom(this.index)
      // 播放中保持比启动阈值更大的“前瞻缓冲”，大章节也不容易读一半断粮。
      const desired = this.playing ? this.targetBufferMs + 20000 : this.targetBufferMs
      if (remaining >= desired && this.playing) {
        // 缓冲足够：稍等再检查，避免无意义的请求抢占
        await this.sleep(300, generation)
        continue
      }
      if (
        this.playing &&
        remaining < this.targetBufferMs &&
        Date.now() - (this.lastSynthAt || 0) > 20000
      ) {
        this.onStatus('合成较慢，正在等待下一段…（可能被限速）', 'buffering')
      }
      const start = this.nextToSynthesize
      const batch = this.chunks.slice(start, start + SYNTH_BATCH)
      const items = batch.map((chunk) => ({ text: chunk.text, voice: chunk.voice || this.voiceId }))
      // 网络抖动/限速时重试，避免一次失败就让整章朗读中断。
      let data = null
      let attempt = 0
      for (;;) {
        try {
          data = await api.synth(items, 1.0)
        } catch (error) {
          if (this.stopped || generation !== this.generation) return
          if (attempt < 2) {
            attempt += 1
            await this.sleep(700 * attempt, generation)
            continue
          }
          this.onError(error instanceof Error ? error : new Error(String(error)))
          return
        }
        if (this.stopped || generation !== this.generation) return
        const results = data?.results || []
        const hasFailure = results.some((item) => !item || !item.url)
        if (hasFailure && attempt < 2) {
          attempt += 1
          await this.sleep(700 * attempt, generation)
          continue
        }
        break
      }
      const results = data?.results || []
      for (let i = 0; i < batch.length; i += 1) {
        const result = results[i]
        if (result && result.url) {
          this.results[start + i] = {
            url: result.url,
            durationMs: result.durationMs || 1000,
          }
          this.lastSynthAt = Date.now()
          // 播放可能早已开始（首块就够缓冲），这里补上“预加载下一块”。
          if (this.playing) this.primeNext()
        } else {
          this.synthFailed = true
        }
        this.nextToSynthesize = start + i + 1
        this.onStatus(
          `正在合成 ${this.nextToSynthesize}/${this.chunks.length}`,
          'synth',
          { done: this.nextToSynthesize, total: this.chunks.length },
        )
        if (!this.playing) this.maybeStartPlayback(generation)
      }
      if (this.synthFailed) {
        this.onError(new Error(results?.find?.((item) => item?.error)?.error || '语音合成失败'))
        return
      }
      this.maybeStartPlayback(generation)
    }
  }

  maybeStartPlayback(generation) {
    if (this.playing || this.paused || this.stopped || generation !== this.generation) return
    const buffered = this.bufferedMsFrom(this.index)
    const allDone = this.nextToSynthesize >= this.chunks.length
    // 「完整预合成」：短页/短章先全部合成完再播（与桌面版一致）。
    if (this.preSynthesizeAll && !allDone) return
    if (!allDone && buffered < this.targetBufferMs) return
    this.playing = true
    this.playCurrent(generation)
  }

  playCurrent(generation) {
    if (this.stopped || this.paused || generation !== this.generation) return
    if (this.index >= this.chunks.length) {
      this.finish()
      return
    }
    const result = this.results[this.index]
    if (!result) {
      // 当前块还没合成好（缓冲跟不上）：提示“缓冲中”，合成完成后自动继续。
      if (!this.buffering) {
        this.buffering = true
        this.onStatus('缓冲中…（等下一段合成）', 'buffering')
      }
      setTimeout(() => this.playCurrent(generation), 200)
      return
    }
    this.buffering = false
    const audio = this.ensureAudio()
    this.stopWarmAudio()
    audio.loop = false
    audio.src = result.url
    audio.playbackRate = this.speed
    try {
      audio.currentTime = 0
    } catch {
      /* ignore */
    }
    this.startTracking(generation)
    const playPromise = audio.play()
    if (playPromise && playPromise.catch) {
      playPromise
        .then(() => this.handlePlayStarted(generation))
        .catch((error) => this.handlePlayError(error, generation))
    } else {
      this.handlePlayStarted(generation)
    }
    const chunk = this.chunks[this.index]
    this.onPosition({
      start: chunk.segments[0]?.start ?? 0,
      length: chunk.segments[0]?.length ?? 0,
      progress: 0,
      chunkIndex: this.index,
    })
    this.onStatus('朗读中…', 'playing')
    this.primeNext()
  }

  handlePlayStarted(generation) {
    if (generation !== this.generation || this.stopped) return
    this.needsGesture = false
    this.onStarted()
  }

  handlePlayError(error, generation) {
    if (this.stopped || generation !== this.generation) return
    const name = error?.name || ''
    // 切换 src / 暂停会打断上一个 play() 的 promise，这类 AbortError 不算失败。
    if (name === 'AbortError') {
      if (!this.paused && this.index < this.chunks.length && this.results[this.index]) {
        setTimeout(() => this.playCurrent(generation), 120)
      }
      return
    }
    if (name === 'NotAllowedError') {
      this.needsGesture = true
      this.onStatus('手机浏览器需要点一次才能播放：请点「▶ 点击播放」', 'needs-gesture')
      this.onNeedsGesture()
      return
    }
    if (name === 'NotSupportedError' || name === 'NotSupported') {
      this.onError(
        new Error(
          '播放失败：手机浏览器不支持当前音频格式（WAV）。建议改用 Edge/Chrome/系统浏览器打开，并确认服务端合成正常。',
        ),
      )
      return
    }
    this.onError(new Error(`播放失败：${error?.message || name || error}`))
  }

  /**
   * 由用户点击同步调用：在真实手势里启动当前已合成好的音频。
   * 返回 false 表示当前块还没合成好（调用方提示“正在合成”）。
   */
  forcePlay() {
    if (this.stopped) return false
    const result = this.results?.[this.index]
    if (!result) return false
    this.paused = false
    this.playing = true
    this.needsGesture = false
    const audio = this.ensureAudio()
    this.stopWarmAudio()
    audio.loop = false
    if (!audio.src || audio.src !== new URL(result.url, location.href).href) {
      audio.src = result.url
    }
    audio.playbackRate = this.speed
    const playPromise = audio.play()
    if (playPromise && playPromise.catch) {
      playPromise
        .then(() => this.handlePlayStarted(this.generation))
        .catch((error) => this.handlePlayError(error, this.generation))
    } else {
      this.handlePlayStarted(this.generation)
    }
    this.startTracking(this.generation)
    this.onStatus('朗读中…', 'playing')
    this.primeNext()
    return true
  }

  /**
   * 跳过当前/回退到上一合成块（系统锁屏「下一首/上一首」或快进快退映射到句段）。
   * 返回是否发生了跳转。
   */
  skipChunk(delta) {
    if (this.stopped || !this.chunks?.length) return false
    const target = Math.max(0, Math.min(this.chunks.length - 1, this.index + delta))
    if (target === this.index) return false
    this.index = target
    this.paused = false
    this.playing = true
    this.buffering = false
    if (this.audio) {
      try {
        this.audio.pause()
      } catch {
        /* ignore */
      }
    }
    this.playCurrent(this.generation)
    return true
  }

  handleChunkEnded() {
    if (this.stopped) return
    this.index += 1
    const generation = this.generation
    if (this.index >= this.chunks.length) {
      this.finish()
      return
    }
    // 下一块已预加载：直接切换元素播放，块间空档更小。
    if (this.playPreloaded(generation)) {
      return
    }
    this.playCurrent(generation)
  }

  finish() {
    this.stopWarmAudio()
    this.stopTracking()
    this.playing = false
    this.stopped = true
    this.onPosition({ start: -1, length: 0, progress: 0, chunkIndex: -1 })
    this.onEnded()
  }

  startTracking(generation) {
    this.stopTracking()
    this.trackTimer = setInterval(() => {
      if (this.stopped || this.paused || generation !== this.generation) return
      const audio = this.audio
      const chunk = this.chunks[this.index]
      const result = this.results[this.index]
      if (!audio || !chunk || !result) return
      const duration = Math.max(0.05, (result.durationMs || 1000) / 1000)
      const fraction = Math.min(1, Math.max(0, audio.currentTime / duration))
      const charPosition = fraction * chunk.totalChars
      let consumed = 0
      for (let i = 0; i < chunk.segments.length; i += 1) {
        const segment = chunk.segments[i]
        const length = Math.max(1, segment.length)
        const isLast = i === chunk.segments.length - 1
        if (charPosition < consumed + length || isLast) {
          const progress = Math.min(1, Math.max(0, (charPosition - consumed) / length))
          this.onPosition({
            start: segment.start,
            length: segment.length,
            progress,
            chunkIndex: this.index,
          })
          break
        }
        consumed += length
      }
    }, 100)
  }

  stopTracking() {
    if (this.trackTimer) {
      clearInterval(this.trackTimer)
      this.trackTimer = null
    }
  }

  pause() {
    if (this.stopped) return
    this.paused = true
    this.ensureAudio().pause()
    this.onStatus('已暂停', 'paused')
  }

  resume() {
    if (this.stopped) return
    this.paused = false
    const audio = this.ensureAudio()
    if (audio.src && !audio.src.startsWith('data:')) {
      const promise = audio.play()
      if (promise && promise.catch) {
        promise.catch((error) => this.handlePlayError(error, this.generation))
      }
      this.onStatus('朗读中…', 'playing')
    } else {
      this.playCurrent(this.generation)
    }
  }

  setSpeed(speed) {
    this.playbackRate = speed
    if (this.audio) this.audio.playbackRate = speed
  }

  stop(cancelRemote = true) {
    this.generation += 1
    this.stopped = true
    this.playing = false
    this.paused = false
    this.needsGesture = false
    this.stopTracking()
    this.stopWarmAudio()
    this.buffering = false
    for (const audio of [this.audio, this.preloadAudio]) {
      if (!audio) continue
      try {
        audio.pause()
        audio.removeAttribute('src')
        audio.load()
      } catch {
        /* ignore */
      }
    }
    this.audioWarmed = false
    if (cancelRemote) {
      api.cancelSynth().catch(() => {})
    }
  }

  sleep(ms, generation) {
    return new Promise((resolve) => {
      setTimeout(() => resolve(), ms)
      void generation
    })
  }

  /** 预取下一章：把音频合成进服务端缓存（不播放）。 */
  async prefetchChapter(bookId, chapterIndex, voiceId, provider, limit = 400) {
    try {
      const plan = await api.plan(bookId, chapterIndex)
      const chunks = (plan?.chunks || []).slice(0, limit)
      for (let i = 0; i < chunks.length; i += 6) {
        const batch = chunks.slice(i, i + 6).map((chunk) => ({
          text: chunk.text,
          voice: chunk.voice || voiceId,
        }))
        try {
          await api.synth(batch, 1.0)
        } catch {
          return
        }
        await new Promise((resolve) => setTimeout(resolve, 50))
      }
      void provider
    } catch {
      /* 预取失败不影响当前朗读 */
    }
  }
}
