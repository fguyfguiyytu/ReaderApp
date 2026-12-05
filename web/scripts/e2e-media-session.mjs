// 锁屏媒体信息（Media Session）+ 朗读连续性改动验证。
import puppeteer from 'puppeteer-core'

const base = process.argv[2] || 'http://127.0.0.1:8765'
const edge = process.env.EDGE_PATH || 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

const browser = await puppeteer.launch({
  executablePath: edge,
  headless: 'new',
  args: ['--disable-gpu', '--autoplay-policy=no-user-gesture-required'],
})
const page = await browser.newPage()
await page.setViewport({ width: 390, height: 844, deviceScaleFactor: 2, isMobile: true, hasTouch: true })
await page.setUserAgent(
  'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Mobile Safari/537.36',
)
const errors = []
page.on('console', (m) => {
  if (m.type() === 'error') errors.push(m.text())
})
page.on('pageerror', (e) => errors.push(String(e)))

try {
  await page.goto(`${base}/`, { waitUntil: 'networkidle2' })
  await sleep(1200)
  const card = await page.$eval('.book-card', (node) => node.getBoundingClientRect().toJSON())
  await page.touchscreen.tap(card.x + card.width / 2, card.y + 80)
  await page.waitForSelector('.reader-body p', { timeout: 15000 })
  await sleep(800)

  const supports = await page.evaluate(() => 'mediaSession' in navigator && 'MediaMetadata' in window)
  console.log(`mediaSession supported=${supports}`)
  console.log(`mobileBufferTargetMs=${await page.evaluate(() => window.__readerTts?.targetBufferMs)}`)

  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === '朗读本页')
    button?.click()
  })
  let playing = false
  for (let i = 0; i < 90; i += 1) {
    await sleep(500)
    playing = await page.evaluate(() => {
      const engine = window.__readerTts
      return !!(engine && engine.audio && !engine.audio.paused && engine.audio.currentTime > 0.2)
    })
    if (playing) break
  }
  console.log(`playing=${playing}`)
  await sleep(2500)

  const session = await page.evaluate(() => ({
    state: navigator.mediaSession?.playbackState,
    title: navigator.mediaSession?.metadata?.title || '',
    artist: navigator.mediaSession?.metadata?.artist || '',
    album: navigator.mediaSession?.metadata?.album || '',
    docTitle: document.title,
    preloadSrc: window.__readerTts?.preloadAudio?.src || '',
    index: window.__readerTts?.index,
  }))
  console.log(`playbackState=${session.state}`)
  console.log(`metadata.title=${session.title}`)
  console.log(`metadata.artist=${session.artist}`)
  console.log(`metadata.album=${session.album}`)
  console.log(`document.title=${session.docTitle}`)
  console.log(`preloadSrcSet=${!!session.preloadSrc}`)
  console.log(`index=${session.index}`)

  // 锁屏“下一首”映射为跳一段
  const beforeIndex = session.index
  const skipped = await page.evaluate(() => window.__readerTts?.skipChunk(1))
  await sleep(1200)
  const afterIndex = await page.evaluate(() => window.__readerTts?.index)
  console.log(`skipChunk ok=${skipped} index ${beforeIndex} -> ${afterIndex}`)

  // 暂停 → playbackState=paused
  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === '暂停')
    button?.click()
  })
  await sleep(800)
  console.log(`pausedState=${await page.evaluate(() => navigator.mediaSession?.playbackState)}`)

  // 停止 → playbackState=none，document.title 恢复
  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === '停止')
    button?.click()
  })
  await sleep(900)
  const stopped = await page.evaluate(() => ({
    state: navigator.mediaSession?.playbackState,
    docTitle: document.title,
  }))
  console.log(`stoppedState=${stopped.state} document.title=${stopped.docTitle}`)
  console.log('console errors:', errors.length ? errors : 'none')
} finally {
  await browser.close()
}
