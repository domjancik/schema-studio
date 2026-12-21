// Run after building web/, with Chrome and playwright-core available.
// A fresh non-private profile gives Chrome real installability checks. Never
// accept an installation prompt or write shortcuts to the user's desktop.
const { test } = require('node:test')
const assert = require('node:assert/strict')
const { chromium } = require('playwright-core')
const { once } = require('node:events')
const { assets } = require('./shell.cjs')
const serve = require('../serve.cjs')
const fs = require('node:fs/promises')
const path = require('node:path')
const os = require('node:os')

test('Studio is installable and can open its captured editor offline', { timeout: 45000 }, async t => {
  // Change the shell on a temporary origin without touching development files.
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'studio-pwa-'))
  t.after(() => fs.rm(dir, {recursive:true, force:true}))
  await Promise.all(Object.keys(assets).map(name =>
    fs.copyFile(path.join(__dirname,'../web',name), path.join(dir,name))))
  const server = serve(0, dir)
  t.after(() => server.close())
  await once(server, 'listening')
  const url = 'http://127.0.0.1:' + server.address().port + '/'
  const context = await chromium.launchPersistentContext('', {
    channel: 'chrome', hasTouch: true, viewport: {width: 360, height: 640}
  })
  t.after(() => context.close())
  const errors = []
  const page = await context.newPage()
  page.on('pageerror', error => errors.push(error.message))
  const cdp = await context.newCDPSession(page)
  await cdp.send('Page.enable')
  await page.goto(url)
  await page.waitForSelector('#controls button', {state:'attached'})
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null)
  const manifest = await cdp.send('Page.getAppManifest')
  assert.deepEqual(manifest.errors, [])
  assert.equal(JSON.parse(manifest.data).display, 'standalone')
  assert.deepEqual((await cdp.send('Page.getInstallabilityErrors')).installabilityErrors, [])
  const cached = await page.evaluate(async () => {
    const keys = await caches.keys()
    const cache = await caches.open(keys.find(name => name.startsWith('schema-studio:')))
    return (await cache.keys()).map(req => req.url).sort()
  })
  assert.deepEqual(cached, Object.keys(assets).map(name => url + (name === 'index.html' ? '' : name)).sort())
  await context.setOffline(true)
  await page.reload()
  await page.waitForSelector('#controls button', {state:'attached'})
  await page.keyboard.press('Shift+H')
  await page.waitForFunction(() => document.querySelector('#controls').textContent.includes('Edit Block'))
  assert.equal(await page.evaluate(async () => {
    try { await fetch('./api/status'); return true } catch { return false }
  }), false)
  await context.setOffline(false)
  const index = path.join(dir, 'index.html')
  const title = await page.title()
  await fs.writeFile(index, (await fs.readFile(index, 'utf8')).replace('</title>', ' update</title>'))
  await page.evaluate(async () => (await navigator.serviceWorker.ready).update().then(() => true))
  await page.waitForFunction(async () => !!(await navigator.serviceWorker.ready).waiting)
  assert.equal(await page.title(), title)
  await page.close()
  // A new page opened immediately can keep the old worker alive. Observe
  // activation from the worker instead of depending on an arbitrary delay.
  const worker = context.serviceWorkers().at(-1)
  await worker.evaluate(async () => {
    for (let i = 0; i < 80; i++) {
      if (!self.registration.waiting && (await caches.keys()).length === 1) return
      await new Promise(resolve => setTimeout(resolve, 100))
    }
    throw new Error('Old cache is still retained')
  })
  await context.setOffline(true)
  const updated = await context.newPage()
  await updated.goto(url)
  await updated.waitForSelector('#controls button', {state:'attached'})
  assert.equal(await updated.title(), title + ' update')
  assert.deepEqual(errors, [])
})
