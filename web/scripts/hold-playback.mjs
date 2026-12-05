// 打开书并开始朗读，保持一段时间（供桌面版对话框显示实时状态）。
// 用法：node scripts/hold-playback.mjs <base> <seconds>
import puppeteer from 'puppeteer-core'

const base = process.argv[2] || 'http://127.0.0.1:8757'
const holdSeconds = Number(process.argv[3] || 30)
const edge = process.env.EDGE_PATH || 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

const browser = await puppeteer.launch({
  executablePath: edge,
  headless: 'new',
  args: ['--disable-gpu', '--autoplay-policy=no-user-gesture-required'],
  defaultViewport: { width: 390, height: 844, deviceScaleFactor: 2, isMobile: true, hasTouch: true },
})
const page = await browser.newPage()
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
  console.log(`hold-playback playing=${playing}, hold ${holdSeconds}s`)
  await sleep(holdSeconds * 1000)
} finally {
  await browser.close()
}
