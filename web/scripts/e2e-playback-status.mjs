// 验证 WebUI 页面把朗读状态回报给本地服务（桌面版对话框数据源）。
import puppeteer from 'puppeteer-core'

const base = process.argv[2] || 'http://127.0.0.1:8765'
const edge = process.env.EDGE_PATH || 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

const index = await fetch(`${base}/`)
const html = await index.text()
const token = (html.match(/__READER_TOKEN__\s*=\s*"([0-9a-f]+)"/) || [])[1] || ''
const getStatus = async () => {
  const response = await fetch(`${base}/api/webui/status`, { headers: { 'X-Reader-Token': token } })
  const body = await response.json()
  return body?.playback || null
}

const browser = await puppeteer.launch({
  executablePath: edge,
  headless: 'new',
  args: ['--disable-gpu', '--autoplay-policy=no-user-gesture-required'],
  defaultViewport: { width: 390, height: 844, deviceScaleFactor: 2, isMobile: true, hasTouch: true },
})
const page = await browser.newPage()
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
  await sleep(600)

  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === '朗读本页')
    button?.click()
  })

  let playing = false
  for (let i = 0; i < 90; i += 1) {
    await sleep(500)
    playing = await page.evaluate(() => {
      const engine = window.__readerTts
      return !!(engine && engine.audio && !engine.audio.paused && engine.audio.currentTime > 0.1)
    })
    if (playing) break
  }
  console.log(`playing=${playing}`)
  await sleep(800)

  let playingStatus = null
  for (let i = 0; i < 20; i += 1) {
    const status = await getStatus()
    if (status && status.state === 'playing' && status.currentText) {
      playingStatus = status
      break
    }
    await sleep(300)
  }
  console.log(`status(playing)=${JSON.stringify(playingStatus)}`)
  console.log(`hasChapterTitle=${!!playingStatus?.chapterTitle} hasCurrentText=${!!playingStatus?.currentText}`)
  console.log(`synth=${playingStatus?.synthDone}/${playingStatus?.synthTotal}`)
  console.log(`updatedAtFresh=${playingStatus ? Date.now() - playingStatus.updatedAt < 10000 : false}`)

  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === '暂停')
    button?.click()
  })
  await sleep(900)
  const pausedStatus = await getStatus()
  console.log(`status(paused)=${pausedStatus?.state} currentText=${pausedStatus?.currentText?.slice(0, 40)}`)

  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === '停止')
    button?.click()
  })
  await sleep(900)
  const stoppedStatus = await getStatus()
  console.log(`status(stopped)=${stoppedStatus?.state}`)
  console.log('console errors:', errors.length ? errors : 'none')
} finally {
  await browser.close()
}
