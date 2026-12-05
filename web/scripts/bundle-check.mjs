// 便携包浏览器冒烟：node scripts/bundle-check.mjs <base> <screenshotPath>
import puppeteer from 'puppeteer-core'

const base = process.argv[2] || 'http://127.0.0.1:8767'
const screenshot = process.argv[3] || 'bundle-reader.png'
const edge = process.env.EDGE_PATH || 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'

const browser = await puppeteer.launch({
  executablePath: edge,
  headless: 'new',
  args: ['--disable-gpu'],
  defaultViewport: { width: 1400, height: 900 },
})
const errors = []
const page = await browser.newPage()
page.on('pageerror', (e) => errors.push(String(e)))
page.on('console', (m) => {
  if (m.type() === 'error') errors.push(m.text())
})
try {
  await page.goto(`${base}/`, { waitUntil: 'networkidle2', timeout: 30000 })
  await new Promise((r) => setTimeout(r, 1500))
  const cards = await page.$$eval('.book-card', (nodes) => nodes.length)
  console.log(`bundle cards=${cards}`)
  if (cards === 0) throw new Error('便携包书架上没有书')
  await page.click('.book-card')
  await page.waitForSelector('.reader-body p', { timeout: 15000 })
  await new Promise((r) => setTimeout(r, 800))
  const paragraphs = await page.$$eval('.reader-body p', (nodes) => nodes.length)
  console.log(`bundle paragraphs=${paragraphs}`)
  await page.screenshot({ path: screenshot })
  console.log(`screenshot=${screenshot}`)
  console.log(`bundle errors=${errors.length ? JSON.stringify(errors) : 'none'}`)
  if (errors.length) process.exitCode = 2
} finally {
  await browser.close()
}
