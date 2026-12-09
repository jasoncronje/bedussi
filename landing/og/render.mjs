// node og/render.mjs: renders og/og.html to public/og.png at 1200x630.
// Needs playwright-core and a Chrome (CHROME_PATH).
import { chromium } from 'playwright-core'
import { fileURLToPath } from 'node:url'
const here = (p) => fileURLToPath(new URL(p, import.meta.url))
const b = await chromium.launch({ executablePath: process.env.CHROME_PATH, channel: process.env.CHROME_PATH ? undefined : 'chrome' })
const p = await b.newPage({ viewport: { width: 1200, height: 630 } })
await p.goto('file://' + here('./og.html'))
await p.waitForTimeout(300)
await p.screenshot({ path: here('../public/og.png') })
await b.close()
