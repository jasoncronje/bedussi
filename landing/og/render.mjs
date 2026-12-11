// Run node og/render.mjs <local preview URL> with Chrome installed.
import { chromium } from 'playwright-core'
import { fileURLToPath } from 'node:url'

const browser = await chromium.launch({
  executablePath: process.env.CHROME_PATH,
  channel: process.env.CHROME_PATH ? undefined : 'chrome',
})

async function render({ width, height, scale, output, styles }) {
  const page = await browser.newPage({
    viewport: { width, height },
    deviceScaleFactor: scale,
    reducedMotion: 'reduce',
  })
  await page.goto(process.argv[2] ?? 'https://bedussi.local')
  await page.locator('.hero .bed').waitFor()
  await page.addStyleTag({ content: `
    .pg-nav, .hero .actions, main > :not(.hero), .pg-foot { display: none; }
    .hero { width: 1080px; height: 100vh; padding: 0; }
    .pg-brand img { height: 36px; margin-bottom: 50px; }
    .hero p { font-size: 28px; max-width: 510px; line-height: 1.2; margin-bottom: 0; }
    ${styles}
  ` })
  await page.evaluate(async () => {
    document.querySelector('.hero h1').before(document.querySelector('.pg-brand'))
    document.querySelector('.hero p').textContent = 'Local control for the Eight Sleep Pod.'
    await document.fonts.ready
  })
  await page.screenshot({ path: fileURLToPath(new URL(output, import.meta.url)) })
  await page.close()
}

try {
  await render({ width: 1200, height: 630, scale: 1, output: '../public/og.png', styles: '' })
  await render({
    width: 1280,
    height: 400,
    scale: 2,
    output: '../../docs/brand/banner.png',
    styles: `
      .hero { width: 1100px; grid-template-columns: 60% 40%; }
      .pg-brand img { height: 32px; margin-bottom: 32px; }
      .hero h1 { font-size: 88px; }
      .hero p { margin-top: 26px; }
    `,
  })
} finally {
  await browser.close()
}
