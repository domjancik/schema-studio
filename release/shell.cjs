// Shared by the loopback server and release builds. Never enumerate a directory
// here: only these public files can enter the offline cache.
const fs = require('node:fs')
const path = require('node:path')
const {createHash} = require('node:crypto')
const assets = {
  'index.html': 'text/html; charset=utf-8',
  'manifest.webmanifest': 'application/manifest+json',
  'install.js': 'text/javascript',
  'capture.js': 'text/javascript',
  'studio.js': 'text/javascript',
  'studio_bg.wasm': 'application/wasm',
  'schema-logo-dark-512.png': 'image/png',
  'icon-192.png': 'image/png',
  'icon-maskable-512.png': 'image/png',
  'apple-touch-icon.png': 'image/png',
}
function worker(dir) {
  const read = name => fs.readFileSync(path.join(dir, name))
  const files = Object.keys(assets).map(name => [
    name === 'index.html' ? './' : './' + name,
    'sha256-' + createHash('sha256').update(read(name)).digest('base64')
  ])
  const code = fs.readFileSync(path.join(__dirname, 'offline.js'), 'utf8')
  const version = createHash('sha256').update(JSON.stringify(files)).update(code).digest('hex')
  return 'const version = ' + JSON.stringify(version) + '\nconst files = ' + JSON.stringify(files) + '\n' + code
}
module.exports = {assets, worker}
