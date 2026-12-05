// WebUI 功能验收（真实浏览器 + 真实本地服务 + Piper 离线 TTS）
// 用法：node scripts/e2e.mjs http://127.0.0.1:8765 <outDir>
import fs from 'node:fs'
import path from 'node:path'
import puppeteer from 'puppeteer-core'

const base = process.argv[2] || 'http://127.0.0.1:8765'
const outDir = process.argv[3] || path.join(process.cwd(), '..', 'docs', 'web-screenshots')
const edge = process.env.EDGE_PATH || 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'
fs.mkdirSync(outDir, { recursive: true })

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
const results = []
function check(name, ok, detail = '') {
  results.push({ name, ok, detail })
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? '  (' + detail + ')' : ''}`)
}

const browser = await puppeteer.launch({
  executablePath: edge,
  headless: 'new',
  args: ['--disable-gpu', '--no-first-run', '--autoplay-policy=no-user-gesture-required'],
  defaultViewport: { width: 1400, height: 900 },
})
const consoleErrors = []
const pageErrors = []
const page = await browser.newPage()
page.on('console', (m) => {
  if (m.type() === 'error') consoleErrors.push(m.text())
})
page.on('pageerror', (e) => pageErrors.push(String(e)))

const shot = async (name) => {
  const file = path.join(outDir, name)
  await page.screenshot({ path: file })
  console.log(`screenshot=${file}`)
}
const text = (selector) => page.$eval(selector, (node) => node.textContent.trim())
const clickButton = (label) =>
  page.evaluate((wanted) => {
    const button = [...document.querySelectorAll('button')].find(
      (item) => item.textContent.trim() === wanted,
    )
    if (!button) return false
    button.click()
    return true
  }, label)

try {
  await page.goto(`${base}/`, { waitUntil: 'networkidle2', timeout: 30000 })
  // 先把阅读设置重置为默认，保证断言不受上次运行影响。
  await page.evaluate(async () => {
    const token = window.__READER_TOKEN__
    await fetch('/api/settings/reader', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json', 'X-Reader-Token': token },
      body: JSON.stringify({
        fontFamily: 'Microsoft YaHei UI',
        fontSize: 18,
        lineHeight: 34,
        margin: 36,
        theme: 'dark',
        followTts: false,
        wordTracking: false,
      }),
    })
  })
  await page.reload({ waitUntil: 'networkidle2' })
  // 重置阅读进度到第 1 章开头，保证章节断言稳定。
  await page.evaluate(async () => {
    const token = window.__READER_TOKEN__
    const books = await (
      await fetch('/api/books', { headers: { 'X-Reader-Token': token } })
    ).json()
    if (books.length > 0) {
      await fetch(`/api/books/${books[0].id}/progress`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json', 'X-Reader-Token': token },
        body: JSON.stringify({ chapterIndex: 0, charOffset: 0 }),
      })
    }
  })
  await page.reload({ waitUntil: 'networkidle2' })
  await sleep(1200)

  // 1. 书架
  const cards = await page.$$eval('.book-card', (nodes) => nodes.length)
  check('书架渲染书籍卡片', cards > 0, `cards=${cards}`)
  await shot('e2e-01-library.png')

  // 书架搜索过滤
  const searchBox = await page.$('.library-search input')
  await searchBox.click()
  await searchBox.type('星辰', { delay: 40 })
  await sleep(400)
  const filtered = await page.$$eval('.book-card', (nodes) => nodes.length)
  check('书架搜索过滤', filtered >= 1, `filtered=${filtered}`)
  await page.keyboard.press('Escape')
  await sleep(300)
  const restored = await page.$$eval('.book-card', (nodes) => nodes.length)
  check('书架 Esc 清空搜索', restored === cards, `restored=${restored}`)

  // 2. 打开阅读页
  await page.click('.book-card')
  await page.waitForSelector('.reader-body p', { timeout: 15000 })
  await sleep(600)
  const paragraphCount = await page.$$eval('.reader-body p', (nodes) => nodes.length)
  check('阅读页正文渲染', paragraphCount > 0, `paragraphs=${paragraphCount}`)
  check('章节标题显示', (await text('.reader-chapter-title')).includes('第 1/'), await text('.reader-chapter-title'))
  await shot('e2e-02-reader.png')

  // 3. 朗读 + 文字跟踪
  check('点击朗读本页', await clickButton('朗读本页'))
  let playing = false
  for (let i = 0; i < 60; i += 1) {
    await sleep(500)
    playing = await page.evaluate(() => {
      const engine = window.__readerTts
      return !!(engine && engine.audio && !engine.audio.paused && engine.audio.currentTime > 0.1)
    })
    if (playing) break
  }
  check('音频开始播放', playing)
  await sleep(1500)
  const tracking = await page.evaluate(() => {
    if (!window.CSS || !CSS.highlights) return { supported: false }
    const highlight = CSS.highlights.get('reader-tracking')
    const ranges = highlight ? [...highlight].length : 0
    return { supported: true, ranges }
  })
  check('文字跟踪高亮存在', tracking.supported ? tracking.ranges > 0 : false, JSON.stringify(tracking))
  await shot('e2e-03-tts-tracking.png')

  // 4. 暂停 / 继续
  check('点击暂停', await clickButton('暂停'))
  await sleep(600)
  const pausedState = await page.evaluate(() => ({
    paused: window.__readerTts?.audio?.paused,
    t: window.__readerTts?.audio?.currentTime,
  }))
  await sleep(1500)
  const pausedState2 = await page.evaluate(() => ({
    paused: window.__readerTts?.audio?.paused,
    t: window.__readerTts?.audio?.currentTime,
  }))
  check(
    '暂停后音频停止推进',
    pausedState.paused === true && Math.abs(pausedState2.t - pausedState.t) < 0.15,
    `${pausedState.t?.toFixed?.(2)} -> ${pausedState2.t?.toFixed?.(2)}`,
  )
  check('状态栏显示已暂停', (await text('.reader-status')).includes('已暂停'), await text('.reader-status'))
  await shot('e2e-04-paused.png')

  check('点击继续', await clickButton('继续'))
  await sleep(1500)
  const resumed = await page.evaluate(() => ({
    paused: window.__readerTts?.audio?.paused,
    t: window.__readerTts?.audio?.currentTime,
  }))
  check('继续后恢复播放', resumed.paused === false && resumed.t > pausedState2.t, `t=${resumed.t?.toFixed?.(2)}`)

  // 5. 逐字跟踪（默认设置已重置为关闭，这里通过调试钩子开启，避免依赖组件内部结构）
  await page.evaluate(() => window.__readerDebug?.setWordTrack(true))
  await sleep(1500)
  const wordHighlight = await page.evaluate(() => {
    const highlight = CSS.highlights?.get('reader-word')
    return highlight ? [...highlight].length : 0
  })
  check('逐字高亮存在', wordHighlight > 0, `ranges=${wordHighlight}`)
  await shot('e2e-05-word-tracking.png')

  // 6. 停止
  check('点击停止', await clickButton('停止'))
  await sleep(500)
  check('停止后状态', (await text('.reader-status')).includes('已停止'), await text('.reader-status'))

  // 7. 搜索 + 跳转 + F3
  await page.keyboard.down('Control')
  await page.keyboard.press('KeyF')
  await page.keyboard.up('Control')
  await sleep(600)
  const modalVisible = await page.$('.modal')
  check('Ctrl+F 打开搜索框', !!modalVisible)
  const modalInput = await page.$('.modal input')
  await modalInput.click()
  await modalInput.type('母亲', { delay: 50 })
  await sleep(1500)
  const resultCount = await page.$$eval('.modal .list-row', (nodes) => nodes.length)
  check('搜索返回结果', resultCount > 0, `results=${resultCount}`)
  await shot('e2e-06-search.png')
  await page.click('.modal .list-row')
  await sleep(800)
  const searchHighlight = await page.evaluate(() => {
    const highlight = CSS.highlights?.get('reader-search')
    return highlight ? [...highlight].length : 0
  })
  check('搜索命中高亮', searchHighlight > 0, `ranges=${searchHighlight}`)
  await page.keyboard.press('F3')
  await sleep(600)
  check('F3 切换命中', (await text('.reader-status')).includes('命中'), await text('.reader-status'))
  await shot('e2e-07-search-highlight.png')

  // 8. 书签
  check('打开书签', await clickButton('书签'))
  await sleep(600)
  check('添加当前位置书签', await clickButton('添加当前位置'))
  await sleep(800)
  const bookmarkRows = await page.$$eval('.modal .list-row', (nodes) => nodes.length)
  check('书签列表出现记录', bookmarkRows > 0, `rows=${bookmarkRows}`)
  await shot('e2e-08-bookmarks.png')
  // 删除该书签
  await page.evaluate(() => {
    const button = [...document.querySelectorAll('.modal .list-row button')].find(
      (item) => item.textContent.trim() === '删除',
    )
    button?.click()
  })
  await sleep(800)
  check('关闭书签', await clickButton('关闭'))

  // 9. 排版（浅色主题）
  check('打开排版', await clickButton('排版'))
  await sleep(500)
  await shot('e2e-09-typography.png')
  const themeApplied = await page.evaluate(() => {
    const reader = document.querySelector('.reader')
    return reader?.className || ''
  })
  check('阅读主题类名', themeApplied.includes('reader-theme-'), themeApplied)

  // 10. 目录跳章
  check('打开目录', await clickButton('目录'))
  await sleep(500)
  const tocItems = await page.$$eval('.toc-item', (nodes) => nodes.length)
  check('目录渲染', tocItems >= 3, `items=${tocItems}`)
  await shot('e2e-10-toc.png')
  await page.evaluate(() => {
    const items = [...document.querySelectorAll('.toc-item')]
    items[1]?.click()
  })
  await sleep(1500)
  check('目录跳章生效', (await text('.reader-chapter-title')).includes('第 2/'), await text('.reader-chapter-title'))
  await shot('e2e-11-chapter2.png')

  // 11. 右键菜单“从这里开始朗读”
  const contextReady = await page.evaluate(() => {
    const paragraph = document.querySelectorAll('.reader-body p')[1]
    if (!paragraph) return false
    paragraph.dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 420, clientY: 320 }),
    )
    return true
  })
  await sleep(400)
  const menuItems = await page.$$eval('.context-menu .item', (nodes) => nodes.map((node) => node.textContent.trim()))
  check('右键菜单出现', contextReady && menuItems.length === 3, menuItems.join('|'))
  await shot('e2e-12-context-menu.png')
  await page.evaluate(() => {
    const item = [...document.querySelectorAll('.context-menu .item')].find(
      (node) => node.textContent.trim() === '从这里开始朗读',
    )
    item?.click()
  })
  await sleep(25000)
  const readingFromHere = await page.evaluate(() =>
    window.__readerTts?.audio ? !window.__readerTts.audio.paused || window.__readerTts.audio.currentTime > 0 : false,
  )
  check('右键“从这里开始朗读”启动朗读', !!readingFromHere)
  await clickButton('停止')
  await sleep(400)

  console.log('\nconsole errors:', consoleErrors.length ? consoleErrors : 'none')
  console.log('page errors:', pageErrors.length ? pageErrors : 'none')
  const failed = results.filter((item) => !item.ok)
  console.log(`\n=== ${results.length - failed.length}/${results.length} checks passed ===`)
  if (failed.length) {
    console.log('failed checks:')
    for (const item of failed) console.log(` - ${item.name} ${item.detail}`)
    process.exitCode = 2
  }
  if (consoleErrors.length || pageErrors.length) process.exitCode = 3
} finally {
  await browser.close()
}
