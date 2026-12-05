import puppeteer from 'puppeteer-core'

const edge = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'
const base = process.argv[2] || 'http://127.0.0.1:8765'

const browser = await puppeteer.launch({
  executablePath: edge,
  headless: 'new',
  args: ['--disable-gpu'],
  defaultViewport: { width: 1400, height: 900 },
})
const page = await browser.newPage()
await page.goto(`${base}/`, { waitUntil: 'networkidle2' })
await new Promise((r) => setTimeout(r, 1200))

const data = await page.evaluate(() => {
  const toolbar = document.querySelector('.library-toolbar')
  const header = document.querySelector('.library-header')
  const describe = (el) => {
    if (!el) return null
    const rect = el.getBoundingClientRect()
    const style = getComputedStyle(el)
    return {
      tag: el.tagName,
      cls: el.className?.toString?.(),
      rect: [Math.round(rect.x), Math.round(rect.y), Math.round(rect.width), Math.round(rect.height)],
      display: style.display,
      flex: `${style.flexGrow}/${style.flexShrink}/${style.flexBasis}`,
      width: style.width,
      minWidth: style.minWidth,
      overflow: style.overflow,
      children: [...el.children].map((child) => {
        const r = child.getBoundingClientRect()
        const s = getComputedStyle(child)
        return {
          tag: child.tagName,
          cls: child.className?.toString?.(),
          rect: [Math.round(r.x), Math.round(r.y), Math.round(r.width), Math.round(r.height)],
          display: s.display,
          width: s.width,
          flex: `${s.flexGrow}/${s.flexShrink}/${s.flexBasis}`,
          html: child.outerHTML.slice(0, 300),
        }
      }),
    }
  }
  return { header: describe(header), toolbar: describe(toolbar), toolbarHtml: toolbar?.outerHTML?.slice(0, 1500) }
})
console.log(JSON.stringify(data, null, 2))
await browser.close()
