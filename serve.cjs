const path = require('node:path'), http = require('node:http'), fs = require('node:fs')
const {assets, worker} = require('./release/shell.cjs')
module.exports = function serve(port, dir = path.join(__dirname, 'web')) {
  return http.createServer((req, res) => {
    const file = new URL(req.url, 'http://127.0.0.1').pathname.slice(1) || 'index.html'
    res.setHeader('Cache-Control', 'no-cache')
    if (file === 'sw.js') {
      res.setHeader('Content-Type', 'text/javascript')
      try { res.end(worker(dir)) } catch { res.writeHead(503).end() }
      return
    }
    if (!Object.hasOwn(assets, file)) return res.writeHead(404).end()
    res.setHeader('Content-Type', assets[file])
    fs.createReadStream(path.join(dir, file)).on('error', () => res.writeHead(404).end()).pipe(res)
  }).listen(port, '127.0.0.1')
}
if (require.main === module) { module.exports(8751); console.log('http://127.0.0.1:8751/') }
