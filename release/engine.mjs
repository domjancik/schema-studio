// Materialize only the engine files used by Studio, without cloning the upstream repository.
import {createHash} from 'node:crypto'
import {mkdir, readFile, rename, writeFile, mkdtemp} from 'node:fs/promises'
import {existsSync} from 'node:fs'
import {dirname, join} from 'node:path'
import {setTimeout as delay} from 'node:timers/promises'

const {revision, prefix, files} = JSON.parse(await readFile('engine.lock.json', 'utf8'))
if (!/^[a-f0-9]{40}$/.test(revision) || !/^(?:[a-zA-Z0-9_-]+\/)*$/.test(prefix))
  throw Error('Expected an immutable schema-rs commit and a relative engine prefix')
const paths = Object.keys(files)
for (const path of paths) {
  if (!/^src\/(?:[\w-]+\/)*[\w-]+\.(rs|json)$/.test(path) || !/^[a-f0-9]{64}$/.test(files[path]))
    throw Error('Invalid engine lock entry: ' + path)
}
for (const need of ['src/engine.rs','src/show.rs','src/performance.rs','src/block-contract.json']) {
  if (!files[need]) throw Error('Missing engine input: ' + need)
}
const existing = existsSync('headless')
const root = existing ? 'headless' : await mkdtemp('.engine-')
async function download(path) {
  const url = 'https://raw.githubusercontent.com/domjancik/schema-rs/' + revision + '/' + prefix + path
  for (let attempt=1; ; attempt++) {
    try {
      const res = await fetch(url, {redirect:'error', signal:AbortSignal.timeout(30000)})
      if (!res.ok) throw Error(path + ' HTTP ' + res.status)
      return await res.text()
    } catch (err) {
      if (attempt >= 3) throw err
      await delay(1000 * attempt)
    }
  }
}
async function worker() {
  while (paths.length) {
    const path=paths.pop(), file=join(root, path)
    const missing=!existsSync(file)
    const body=(missing ? await download(path) : await readFile(file,'utf8')).replaceAll('\r\n','\n')
    if (createHash('sha256').update(body).digest('hex') !== files[path])
      throw Error('Unexpected engine content at ' + path + '. Check the pin and move stale headless/ aside.')
    if (missing) {
      await mkdir(dirname(file), {recursive:true})
      await writeFile(file,body,{flag:'wx'})
    }
  }
}
await Promise.all(Array.from({length:5},worker))
if (!existing) await rename(root,'headless')
console.log('Verified schema-rs',revision,Object.keys(files).length,'files')
