// 大章节连续性验证：长时间朗读时合成进度与播放块是否持续推进、是否出现长时间缓冲。
import puppeteer from 'puppeteer-core'

const base = process.argv[2] || 'http://127.0.0.1:8765'
const seconds = Number(process.argv[3] || 90)
const edge = process.env.EDGE_PATH || 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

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
try {
  await page.goto(`${base}/`, { waitUntil: 'networkidle2' })
  await sleep(1200)
  await page.click('.book-card')
  await page.waitForSelector('.reader-body p', { timeout: 20000 })
  await sleep(800)
  await page.evaluate(() => {
    ;[...document.querySelectorAll('button')].find((b) => b.textContent.trim() === '朗读本章')?.click()
  })

  const samples = []
  let maxStall = 0
  let stallStart = 0
  for (let i = 0; i < seconds; i += 1) {
    await sleep(1000)
    const state = await page.evaluate(() => {
      const e = window.__readerTts
      return {
        status: document.querySelector('.reader-status')?.textContent?.trim() || '',
        synthDone: e?.nextToSynthesize || 0,
        synthTotal: e?.chunks?.length || 0,
        index: e?.index ?? -1,
        audioTime: e?.audio?.currentTime || 0,
        paused: e?.audio?.paused ?? true,
        buffering: !!e?.buffering,
        playing: !!e?.playing,
      }
    })
    state.t = i + 1
    samples.push(state)
    if (state.buffering) {
      if (!stallStart) stallStart = i + 1
    } else {
      if (stallStart) {
        maxStall = Math.max(maxStall, i + 1 - stallStart)
        stallStart = 0
      }
    }
    if ((i + 1) % 15 === 0) {
      console.log(
        `t=${i + 1}s synth=${state.synthDone}/${state.synthTotal} index=${state.index} audioTime=${state.audioTime.toFixed(1)} buffering=${state.buffering} status=${state.status}`,
      )
    }
  }
  if (stallStart) {
    maxStall = Math.max(maxStall, seconds - stallStart + 1)
  }
  const first = samples[0]
  const last = samples[samples.length - 1]
  const progressed = last.synthDone > first.synthDone && last.index > first.index
  console.log(
    `summary: synth ${first.synthDone}->${last.synthDone}, index ${first.index}->${last.index}, maxBufferingRun=${maxStall}s, progressed=${progressed}`,
  )
  console.log('last status:', last.status)
  console.log('console errors:', errors.length ? errors : 'none')
} finally {
  await browser.close()
}
