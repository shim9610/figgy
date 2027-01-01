// Runs crates/web/monotonic-zoom-bench.html in a browser with Playwright
// and prints its result as one `RESULT {...}` JSON line. Started by
// ci/monotonic_zoom_bench.py, which serves crates/web and measures the
// browser's process memory from outside.
//
// usage: node ci/monotonic_zoom_browser.cjs <page url>
// env:   BENCH_BROWSER_CHANNEL  "chrome" (default: the installed Chrome, real
//                               GPU) or "chromium" (Playwright's own build)
//        BENCH_HEADLESS=1       headless (default headed: a real window, vsync)
//        BROWSER_ARGS           extra Chromium arguments
//        BENCH_TIMEOUT_S        seconds the page may take (default 3600)
const {chromium} = require('playwright');

(async () => {
  const [url] = process.argv.slice(2);
  if (!url) throw Error('usage: node ci/monotonic_zoom_browser.cjs <page url>');
  const channel = process.env.BENCH_BROWSER_CHANNEL || 'chrome';
  const browser = await chromium.launch({
    channel: channel === 'chromium' ? undefined : channel,
    headless: process.env.BENCH_HEADLESS === '1',
    args: ['--enable-unsafe-webgpu', '--disable-background-timer-throttling',
      '--disable-renderer-backgrounding',
      ...(process.env.BROWSER_ARGS || '').split(/\s+/).filter(Boolean)],
  });
  try {
    const context = await browser.newContext({viewport: {width: 1300, height: 760}, deviceScaleFactor: 1});
    const page = await context.newPage();
    page.on('console', (m) => console.log(`[page] ${m.text()}`));
    page.on('pageerror', (e) => console.log(`[pageerror] ${e.message}`));
    page.on('crash', () => console.log('[crash] the page crashed'));
    await page.goto(url);
    const timeout = Number(process.env.BENCH_TIMEOUT_S || 3600) * 1000;
    await page.waitForFunction(() => window.__bench?.done === true, {}, {timeout, polling: 1000});
    const result = await page.evaluate(() => window.__bench.result);
    result.browser = `${browser.browserType().name()} ${browser.version()} (${channel})`;
    console.log(`RESULT ${JSON.stringify(result)}`);
  } finally {
    await browser.close();
  }
})().catch((error) => { console.error(error); process.exitCode = 1; });
