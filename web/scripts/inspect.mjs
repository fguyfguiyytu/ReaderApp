import puppeteer from 'puppeteer-core'

const edge = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'
const base = process.argv[2] || 'http://127.0.0.1:8765'

const browser = await puppeteer.launch({
  executablePath: edge,
  headless: 'new',
  args: ['--disable-gpu', '--no-first-run'],
  defaultViewport: { width: 1400, height: 900 },
})
const page = await browser.newPage()
page.on('console', (m) => console.log('[console]', m.type(), m.text()))
page.on('pageerror', (e) => console.log('[pageerror]', String(e)))
await page.goto(`${base}/`, { waitUntil: 'networkidle2' })
await new Promise((r) => setTimeout(r, 1500))

const info = await page.evaluate(() => {
  const describe = (el) => {
    const rect = el.getBoundingClientRect()
    const style = getComputedStyle(el)
    return {
      tag: el.tagName,
      cls: el.className?.toString?.().slice(0, 80),
      text: (el.textContent || '').trim().slice(0, 30),
      rect: [Math.round(rect.x), Math.round(rect.y), Math.round(rect.width), Math.round(rect.height)],
      display: style.display,
      visibility: style.visibility,
      opacity: style.opacity,
      background: style.backgroundColor,
      color: style.color,
    }
  }
  return {
    buttons: [...document.querySelectorAll('button')].map(describe),
    inputs: [...document.querySelectorAll('input')].map(describe),
    custom: [...document.querySelectorAll('*')].filter((el) => el.tagName.includes('-')).slice(0, 20).map(describe),
    rootClass: document.querySelector('#app > div')?.className,
    bodyBg: getComputedStyle(document.body).backgroundColor,
  }
})
console.log(JSON.stringify(info, null, 2))
await browser.close()
