// 真实 MiMo 通道的 WebUI 端到端验证（使用真实数据目录里的加密 Key）。
import fs from 'node:fs'
import path from 'node:path'
import puppeteer from 'puppeteer-core'

const base = process.argv[2] || 'http://127.0.0.1:8765'
const outDir = process.argv[3] || path.join(process.cwd(), '..', 'docs', 'web-screenshots')
const edge = process.env.EDGE_PATH || 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'
fs.mkdirSync(outDir, { recursive: true })
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

const browser = await puppeteer.launch({
  executablePath: edge,
  headless: 'new',
  args: ['--disable-gpu', '--autoplay-policy=no-user-gesture-required'],
  defaultViewport: { width: 1400, height: 900 },
})
const errors = []
const page = await browser.newPage()
page.on('console', (m) => {
  if (m.type() === 'error') errors.push(m.text())
})
page.on('pageerror', (e) => errors.push(String(e)))

const shot = async (name) => {
  const file = path.join(outDir, name)
  await page.screenshot({ path: file })
  console.log(`screenshot=${file}`)
}

try {
  await page.goto(`${base}/`, { waitUntil: 'networkidle2', timeout: 30000 })
  await sleep(1500)

  const title = await page.evaluate(() => {
    const cards = [...document.querySelectorAll('.book-card')]
    const target = cards.find((card) => card.textContent.includes('星辰彼岸'))
    target?.click()
    return target?.querySelector('.book-title')?.textContent?.trim()
  })
  console.log(`open book=${title}`)
  if (!title) throw new Error('未找到示例书')
  await page.waitForSelector('.reader-body p', { timeout: 20000 })
  await sleep(800)
  await shot('mimo-01-reader.png')

  const provider = await page.evaluate(() =>
    [...document.querySelectorAll('.reader-ttsbar select option')].length,
  )
  console.log(`voice options=${provider}`)

  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((item) => item.textContent.trim() === '朗读本页')
    button?.click()
  })
  console.log('clicked 朗读本页（MiMo）')

  let playing = false
  let status = ''
  for (let i = 0; i < 90; i += 1) {
    await sleep(1000)
    const state = await page.evaluate(() => {
      const engine = window.__readerTts
      return {
        paused: engine?.audio?.paused,
        time: engine?.audio?.currentTime || 0,
        chunks: engine?.chunks?.length || 0,
        done: engine?.nextToSynthesize || 0,
        text: document.querySelector('.reader-status')?.textContent?.trim() || '',
      }
    })
    status = state.text
    if (state.time > 0.2 && state.paused === false) {
      playing = true
      console.log(`playing after ${i + 1}s: time=${state.time.toFixed(2)} chunks=${state.chunks} synth=${state.done}`)
      break
    }
    if (i % 10 === 0) console.log(`t${i + 1}s status=${state.text} synth=${state.done}/${state.chunks}`)
  }
  console.log(`audio playing=${playing}`)
  await shot('mimo-02-playing.png')

  await sleep(4000)
  const tracking = await page.evaluate(() => {
    const highlight = CSS.highlights?.get('reader-tracking') || CSS.highlights?.get('reader-word')
    return {
      ranges: highlight ? [...highlight].length : 0,
      time: window.__readerTts?.audio?.currentTime || 0,
    }
  })
  console.log(`tracking ranges=${tracking.ranges} audioTime=${tracking.time.toFixed(2)}`)
  await shot('mimo-03-tracking.png')

  // 暂停稳定性
  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((item) => item.textContent.trim() === '暂停')
    button?.click()
  })
  await sleep(800)
  const pausedAt = await page.evaluate(() => ({
    paused: window.__readerTts?.audio?.paused,
    time: window.__readerTts?.audio?.currentTime || 0,
    text: document.querySelector('.reader-status')?.textContent?.trim() || '',
  }))
  await sleep(2500)
  const stillPaused = await page.evaluate(() => ({
    paused: window.__readerTts?.audio?.paused,
    time: window.__readerTts?.audio?.currentTime || 0,
  }))
  console.log(
    `paused=${pausedAt.paused} status=${pausedAt.text} time=${pausedAt.time.toFixed(2)} -> ${stillPaused.time.toFixed(2)}`,
  )
  await shot('mimo-04-paused.png')

  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((item) => item.textContent.trim() === '停止')
    button?.click()
  })
  await sleep(800)
  const finalStatus = await page.evaluate(
    () => document.querySelector('.reader-status')?.textContent?.trim() || '',
  )
  console.log(`final status=${finalStatus}`)
  console.log('console errors:', errors.length ? errors : 'none')
  await shot('mimo-05-stopped.png')
} finally {
  await browser.close()
}
