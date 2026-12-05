// 手机播放问题修复验证：
// 1) /audio Range 请求返回 206（iOS/Android 播放需要）；
// 2) 模拟移动浏览器拦截 play() → 出现「▶ 点击播放」，点击后能播放。
import puppeteer from 'puppeteer-core'

const base = process.argv[2] || 'http://127.0.0.1:8765'
const edge = process.env.EDGE_PATH || 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

// --- 1) 直接请求合成与 Range ---
const index = await fetch(`${base}/`)
const html = await index.text()
const token = (html.match(/__READER_TOKEN__\s*=\s*"([0-9a-f]+)"/) || [])[1] || ''
console.log(`token length=${token.length}`)

const synth = await fetch(`${base}/api/tts`, {
  method: 'POST',
  headers: { 'Content-Type': 'application/json', 'X-Reader-Token': token },
  body: JSON.stringify({ items: [{ text: '手机播放测试。' }], scale: 1.0 }),
})
const synthJson = await synth.json()
const url = synthJson?.results?.[0]?.url
console.log(`synth ok=${!!url} result=${JSON.stringify(synthJson?.results?.[0] || synthJson).slice(0, 160)}`)

if (url) {
  const full = await fetch(`${base}${url}`)
  console.log(`full GET status=${full.status} accept-ranges=${full.headers.get('accept-ranges')} bytes=${full.headers.get('content-length')}`)
  const range = await fetch(`${base}${url}`, { headers: { Range: 'bytes=0-99' } })
  const rangeBytes = (await range.arrayBuffer()).byteLength
  console.log(
    `range GET status=${range.status} content-range=${range.headers.get('content-range')} bytes=${rangeBytes} (expect 206, 100)`,
  )
  const suffix = await fetch(`${base}${url}`, { headers: { Range: 'bytes=-50' } })
  const suffixBytes = (await suffix.arrayBuffer()).byteLength
  console.log(`suffix range status=${suffix.status} bytes=${suffixBytes} (expect 206, 50)`)
}

// --- 2) 模拟 play() 被拦截 ---
const browser = await puppeteer.launch({
  executablePath: edge,
  headless: 'new',
  args: ['--disable-gpu', '--no-first-run'],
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

// 在页面脚本之前注入：真实音频的 play() 第一次被拒绝（模拟手机自动播放策略）。
await page.evaluateOnNewDocument(() => {
  const original = HTMLMediaElement.prototype.play
  window.__allowRealPlay = false
  window.__blockedOnce = false
  HTMLMediaElement.prototype.play = function (...args) {
    const src = this.currentSrc || this.src || ''
    if (src && !src.startsWith('data:') && !window.__allowRealPlay) {
      window.__blockedOnce = true
      return Promise.reject(new DOMException('play() blocked by autoplay policy', 'NotAllowedError'))
    }
    return original.apply(this, args)
  }
})

await page.goto(`${base}/`, { waitUntil: 'networkidle2' })
await sleep(1200)
const card = await page.$eval('.book-card', (node) => node.getBoundingClientRect().toJSON())
await page.touchscreen.tap(card.x + card.width / 2, card.y + 80)
await page.waitForSelector('.reader-body p', { timeout: 15000 })
await sleep(800)

const speakBox = await page.evaluate(() => {
  const button = [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === '朗读本页')
  return button ? button.getBoundingClientRect().toJSON() : null
})
await page.touchscreen.tap(speakBox.x + speakBox.width / 2, speakBox.y + speakBox.height / 2)
console.log('clicked 朗读本页（真实播放会被模拟拦截）')

let gestureButton = false
for (let i = 0; i < 90; i += 1) {
  await sleep(500)
  gestureButton = await page.evaluate(() => {
    return [...document.querySelectorAll('button')].some((b) => b.textContent.includes('点击播放'))
  })
  if (gestureButton) break
}
console.log(`「▶ 点击播放」按钮出现=${gestureButton}`)
const status = await page.$eval('.reader-status', (n) => n.textContent.trim())
console.log(`拦截后的状态文案=${status}`)
const blocked = await page.evaluate(() => window.__blockedOnce)
console.log(`确实发生过 play() 拦截=${blocked}`)
await page.screenshot({ path: 'D:\\新项目\\ReaderApp\\docs\\web-screenshots\\mobile-09-need-gesture.png' })

if (gestureButton) {
  // 用户再点一次：恢复真实 play，点击「▶ 点击播放」应在手势内成功
  await page.evaluate(() => {
    window.__allowRealPlay = true
  })
  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((b) => b.textContent.includes('点击播放'))
    button?.click()
  })
  let playing = false
  for (let i = 0; i < 20; i += 1) {
    await sleep(300)
    playing = await page.evaluate(() => {
      const engine = window.__readerTts
      return !!(engine && engine.audio && !engine.audio.paused && engine.audio.currentTime > 0.05)
    })
    if (playing) break
  }
  console.log(`点击播放后开始出声=${playing}`)
  const status2 = await page.$eval('.reader-status', (n) => n.textContent.trim())
  console.log(`点击播放后的状态=${status2}`)
  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === '停止')
    button?.click()
  })
  await sleep(500)
}
console.log('console errors:', errors.length ? errors : 'none')
await browser.close()
