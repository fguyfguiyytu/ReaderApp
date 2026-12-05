// 移动端适配验收：手机竖屏 / 横屏、触摸菜单、长按右键菜单、朗读、无横向溢出。
// 用法：node scripts/e2e-mobile.mjs http://127.0.0.1:8765 <outDir>
import fs from 'node:fs'
import path from 'node:path'
import puppeteer from 'puppeteer-core'

const base = process.argv[2] || 'http://127.0.0.1:8765'
const outDir = process.argv[3] || path.join(process.cwd(), '..', 'docs', 'web-screenshots')
const edge = process.env.EDGE_PATH || 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'
fs.mkdirSync(outDir, { recursive: true })

const results = []
function check(name, ok, detail = '') {
  results.push({ name, ok, detail })
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? '  (' + detail + ')' : ''}`)
}
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

const browser = await puppeteer.launch({
  executablePath: edge,
  headless: 'new',
  args: ['--disable-gpu', '--no-first-run', '--autoplay-policy=no-user-gesture-required'],
})
const errors = []
const page = await browser.newPage()
page.on('console', (m) => {
  if (m.type() === 'error') errors.push(m.text())
})
page.on('pageerror', (e) => errors.push(String(e)))

const phoneViewport = {
  width: 390,
  height: 844,
  deviceScaleFactor: 2,
  isMobile: true,
  hasTouch: true,
}
await page.setViewport(phoneViewport)
await page.setUserAgent(
  'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Mobile Safari/537.36',
)

const shot = async (name) => {
  const file = path.join(outDir, name)
  await page.screenshot({ path: file })
  console.log(`screenshot=${file}`)
}
const overflow = () =>
  page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)
const tapButton = async (label) => {
  const boxes = await page.$$eval(
    'button',
    (nodes, wanted) =>
      nodes
        .map((node, index) => ({ index, text: node.textContent.trim(), rect: node.getBoundingClientRect().toJSON() }))
        .filter((item) => item.text === wanted),
    label,
  )
  if (!boxes.length) return false
  const { x, y } = { x: boxes[0].rect.x + boxes[0].rect.width / 2, y: boxes[0].rect.y + boxes[0].rect.height / 2 }
  await page.touchscreen.tap(x, y)
  return true
}

try {
  await page.goto(`${base}/`, { waitUntil: 'networkidle2', timeout: 30000 })
  await page.evaluate(async () => {
    const token = window.__READER_TOKEN__
    const books = await (await fetch('/api/books', { headers: { 'X-Reader-Token': token } })).json()
    if (books.length > 0) {
      await fetch(`/api/books/${books[0].id}/progress`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json', 'X-Reader-Token': token },
        body: JSON.stringify({ chapterIndex: 0, charOffset: 0 }),
      })
    }
  })
  await page.reload({ waitUntil: 'networkidle2' })
  await sleep(1500)

  // 1. 书架移动布局
  check('移动端书架无横向溢出', (await overflow()) <= 1, `overflow=${await overflow()}`)
  const columns = await page.$eval('.book-grid', (node) =>
    getComputedStyle(node).gridTemplateColumns.split(' ').filter(Boolean).length,
  )
  check('移动端书架两列网格', columns === 2, `columns=${columns}`)
  const cards = await page.$$eval('.book-card', (nodes) => nodes.length)
  check('移动端书架有书', cards > 0, `cards=${cards}`)
  await shot('mobile-01-library.png')

  // 2. 打开阅读页
  const cardBox = await page.$eval('.book-card', (node) => node.getBoundingClientRect().toJSON())
  await page.touchscreen.tap(cardBox.x + cardBox.width / 2, cardBox.y + 80)
  await page.waitForSelector('.reader-body p', { timeout: 15000 })
  await sleep(800)
  check('移动端阅读页无横向溢出', (await overflow()) <= 1, `overflow=${await overflow()}`)
  const toolbarDisplay = await page.$eval('.reader-toolbar', (node) => getComputedStyle(node).display)
  check('桌面工具栏在移动端隐藏', toolbarDisplay === 'none', `display=${toolbarDisplay}`)
  const menuButtonVisible = await page.evaluate(() =>
    [...document.querySelectorAll('button')].some(
      (node) => node.textContent.includes('☰') && node.getBoundingClientRect().width > 0,
    ),
  )
  check('移动端菜单按钮可见', menuButtonVisible)
  const advancedDisplay = await page.$eval('.tts-advanced', (node) => getComputedStyle(node).display)
  check('朗读高级选项默认折叠', advancedDisplay === 'none', `display=${advancedDisplay}`)
  await shot('mobile-02-reader.png')

  // 3. 移动端菜单
  const menuOpened = await tapButton('☰ 菜单')
  await sleep(600)
  const menuItems = await page.$$eval('.mobile-menu .item', (nodes) => nodes.map((n) => n.textContent.trim()))
  void menuOpened
  check('移动端菜单展开', menuItems.length >= 5, menuItems.join('|'))
  await shot('mobile-03-menu.png')
  await page.evaluate(() => {
    const item = [...document.querySelectorAll('.mobile-menu .item')].find(
      (node) => node.textContent.trim() === '目录',
    )
    item?.click()
  })
  await sleep(600)
  const tocVisible = await page
    .$eval('.toc-pane', (node) => node.getBoundingClientRect().width)
    .catch(() => 0)
  check('移动端目录可用', tocVisible > 0, `width=${Math.round(tocVisible)}`)
  await shot('mobile-04-toc.png')
  await page.evaluate(() => document.querySelector('.toc-overlay')?.click())
  await sleep(400)

  // 4. 朗读高级选项展开 + 朗读
  await page.evaluate(() => {
    const button = [...document.querySelectorAll('button')].find((node) => node.textContent.trim() === '更多')
    button?.click()
  })
  await sleep(500)
  const advancedExpanded = await page.$eval('.tts-advanced', (node) => getComputedStyle(node).display !== 'none')
  check('朗读高级选项可展开', advancedExpanded)
  await shot('mobile-05-tts-expanded.png')

  await tapButton('朗读本页')
  let playing = false
  for (let i = 0; i < 60; i += 1) {
    await sleep(500)
    playing = await page.evaluate(() => {
      const engine = window.__readerTts
      return !!(engine && engine.audio && !engine.audio.paused && engine.audio.currentTime > 0.1)
    })
    if (playing) break
  }
  check('移动端朗读开始播放', playing)
  const tracking = await page.evaluate(() => {
    const highlight = CSS.highlights?.get('reader-tracking') || CSS.highlights?.get('reader-word')
    return highlight ? [...highlight].length : 0
  })
  check('移动端文字跟踪高亮', tracking > 0, `ranges=${tracking}`)
  await shot('mobile-06-playing.png')
  await tapButton('停止')
  await sleep(500)

  // 5. 长按段落 → 右键菜单
  const paragraphBox = await page.evaluate(() => {
    const paragraph = document.querySelectorAll('.reader-body p')[1]
    paragraph?.scrollIntoView({ block: 'center' })
    const rect = paragraph?.getBoundingClientRect()
    return rect ? { x: rect.x, y: rect.y, width: rect.width, height: rect.height } : null
  })
  if (paragraphBox) {
    const x = paragraphBox.x + Math.min(80, paragraphBox.width / 3)
    const y = paragraphBox.y + paragraphBox.height / 2
    await page.touchscreen.touchStart(x, y)
    await sleep(750)
    await page.touchscreen.touchEnd()
    await sleep(500)
    const menuVisible = await page.evaluate(() => !!document.querySelector('.context-menu'))
    check('长按段落弹出菜单', menuVisible)
    await shot('mobile-07-longpress.png')
    if (menuVisible) {
      await page.evaluate(() => {
        const item = [...document.querySelectorAll('.context-menu .item')].find(
          (node) => node.textContent.trim() === '从这里开始朗读',
        )
        item?.click()
      })
      await sleep(15000)
      const startedFromLongPress = await page.evaluate(() => {
        const engine = window.__readerTts
        return !!(engine && engine.audio && (!engine.audio.paused || engine.audio.currentTime > 0))
      })
      check('长按菜单“从这里开始朗读”生效', startedFromLongPress)
      await tapButton('停止')
      await sleep(400)
    }
  } else {
    check('长按段落弹出菜单', false, '未找到段落')
  }

  // 6. 横屏
  await page.setViewport({ width: 844, height: 390, deviceScaleFactor: 2, isMobile: true, hasTouch: true })
  await sleep(800)
  check('横屏无横向溢出', (await overflow()) <= 1, `overflow=${await overflow()}`)
  const topbarHeight = await page.$eval('.reader-topbar', (node) => node.getBoundingClientRect().height)
  check('横屏顶栏不过高', topbarHeight < 130, `height=${Math.round(topbarHeight)}`)
  await shot('mobile-08-landscape.png')

  console.log('\nconsole errors:', errors.length ? errors : 'none')
  const failed = results.filter((item) => !item.ok)
  console.log(`\n=== ${results.length - failed.length}/${results.length} mobile checks passed ===`)
  if (failed.length) {
    for (const item of failed) console.log(` - ${item.name} ${item.detail}`)
    process.exitCode = 2
  }
  if (errors.length) process.exitCode = 3
} finally {
  await browser.close()
}
