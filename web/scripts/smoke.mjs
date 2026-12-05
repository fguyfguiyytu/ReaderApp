// WebUI 冒烟测试：用本机 Edge（puppeteer-core）跑真实浏览器交互。
// 用法：
//   node scripts/smoke.mjs http://127.0.0.1:8757 <outDir>
// 前提：reader-server 已启动并托管 web/dist，数据库里至少有 1 本书。

import fs from 'node:fs'
import path from 'node:path'
import puppeteer from 'puppeteer-core'

const base = process.argv[2] || 'http://127.0.0.1:8757'
const outDir = process.argv[3] || path.join(process.cwd(), '..', 'docs', 'web-screenshots')
const edge =
  process.env.EDGE_PATH ||
  'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'

fs.mkdirSync(outDir, { recursive: true })

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
const shot = async (page, name) => {
  const file = path.join(outDir, name)
  await page.screenshot({ path: file })
  console.log(`screenshot=${file}`)
}

const browser = await puppeteer.launch({
  executablePath: edge,
  headless: 'new',
  args: ['--disable-gpu', '--no-first-run', '--disable-extensions', '--window-size=1400,900'],
  defaultViewport: { width: 1400, height: 900 },
})

const consoleErrors = []
const pageErrors = []
const page = await browser.newPage()
page.on('console', (message) => {
  if (message.type() === 'error') consoleErrors.push(message.text())
})
page.on('pageerror', (error) => pageErrors.push(String(error)))

try {
  console.log(`open ${base}/`)
  await page.goto(`${base}/`, { waitUntil: 'networkidle2', timeout: 30000 })
  await sleep(1500)
  await shot(page, '01-library.png')

  const cardCount = await page.$$eval('.book-card', (nodes) => nodes.length)
  console.log(`library cards=${cardCount}`)
  if (cardCount === 0) throw new Error('书架上没有书，测试无法继续')

  const title = await page.$eval('.book-card .book-title', (node) => node.textContent.trim())
  console.log(`first book=${title}`)

  await page.click('.book-card')
  await page.waitForSelector('.reader-body p', { timeout: 15000 })
  await sleep(1200)
  await shot(page, '02-reader.png')

  const paragraphCount = await page.$$eval('.reader-body p', (nodes) => nodes.length)
  console.log(`paragraphs=${paragraphCount}`)

  // 朗读本页（Piper 通道时几秒即可出声）
  const speakButton = await page.evaluateHandle(() => {
    return [...document.querySelectorAll('button')].find((button) => button.textContent.includes('朗读本页')) || null
  })
  if (speakButton && (await speakButton.asElement())) {
    await speakButton.asElement().click()
    console.log('clicked 朗读本页')
    await sleep(6000)
    await shot(page, '03-tts-playing.png')
    const status = await page.$eval('.reader-status', (node) => node.textContent.trim())
    console.log(`status after speak=${status}`)

    const pauseButton = await page.evaluateHandle(() => {
      return [...document.querySelectorAll('button')].find((button) => button.textContent.trim() === '暂停') || null
    })
    if (pauseButton && (await pauseButton.asElement())) {
      await pauseButton.asElement().click()
      await sleep(1500)
      const pausedStatus = await page.$eval('.reader-status', (node) => node.textContent.trim())
      console.log(`status after pause=${pausedStatus}`)
      await shot(page, '04-paused.png')
      const resumeButton = await page.evaluateHandle(() => {
        return [...document.querySelectorAll('button')].find((button) => button.textContent.trim() === '继续') || null
      })
      if (resumeButton && (await resumeButton.asElement())) {
        await resumeButton.asElement().click()
        await sleep(1200)
      }
      const stopButton = await page.evaluateHandle(() => {
        return [...document.querySelectorAll('button')].find((button) => button.textContent.trim() === '停止') || null
      })
      if (stopButton && (await stopButton.asElement())) {
        await stopButton.asElement().click()
        await sleep(800)
      }
    }
  } else {
    console.log('朗读本页按钮未找到（可能 TTS 未配置）')
  }

  // 搜索
  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((item) => item.textContent.trim() === '搜索')
    button?.click()
  })
  await sleep(800)
  const textBox = await page.$('.modal input, .modal textarea')
  if (textBox) {
    await textBox.click()
    await textBox.type('母亲', { delay: 60 })
    await sleep(2500)
    await shot(page, '05-search.png')
    const resultCount = await page.$$eval('.modal .list-row', (nodes) => nodes.length)
    console.log(`search results=${resultCount}`)
    if (resultCount > 0) {
      await page.click('.modal .list-row')
      await sleep(1200)
      await shot(page, '06-search-highlight.png')
    }
  } else {
    console.log('搜索输入框未找到')
  }

  // 排版：切到浅色主题
  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((item) => item.textContent.trim() === '排版')
    button?.click()
  })
  await sleep(800)
  await shot(page, '07-typography.png')
  const selects = await page.$$('.modal select')
  if (selects.length >= 1) {
    // 主题是模态里最后一个 select
    const themeSelect = selects[selects.length - 1]
    await themeSelect.select('light')
    await sleep(600)
    await shot(page, '08-typography-light.png')
  }
  await page.evaluate(() => {
    const button = [...document.querySelectorAll('.modal button')].find((item) => item.textContent.trim() === '保存')
    button?.click()
  })
  await sleep(1200)
  await shot(page, '09-reader-light.png')

  // 目录
  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((item) => item.textContent.trim() === '目录')
    button?.click()
  })
  await sleep(800)
  await shot(page, '10-toc.png')

  console.log('console errors:', consoleErrors.length ? consoleErrors : 'none')
  console.log('page errors:', pageErrors.length ? pageErrors : 'none')
} finally {
  await browser.close()
}
