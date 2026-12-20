// Materialize only the engine files used by Studio, without cloning the upstream repository.
import {createHash} from 'node:crypto'
import {mkdir, readFile, rename, writeFile, mkdtemp, rmdir} from 'node:fs/promises'
import {execFileSync} from 'node:child_process'
import {existsSync} from 'node:fs'
import {dirname, join} from 'node:path'
import {setTimeout as delay} from 'node:timers/promises'

const [action='locked',branch='main',...extra] = process.argv.slice(2)
if (!['locked','check','update'].includes(action) || extra.length || (action==='locked' && process.argv.length>3))
  throw Error('Usage: node release/engine.mjs [check|update [branch]]')
const original = await readFile('engine.lock.json','utf8')
const {revision: locked, prefix, files} = JSON.parse(original)
const candidate = action !== 'locked'
function tip() {
  execFileSync('git',['check-ref-format','refs/heads/'+branch])
  const ref='refs/heads/'+branch
  const remote='https://github.com/domjancik/schema-rs.git'
  const row=execFileSync('git',['ls-remote','--heads','--exit-code',remote,ref],{encoding:'utf8'}).trim()
  const [sha,name]=row.split('\t')
  if (name!==ref) throw Error('Unexpected engine ref')
  return sha
}
const revision=candidate ? tip() : locked
if (!/^[a-f0-9]{40}$/.test(revision) || !/^(?:[a-zA-Z0-9_-]+\/)*$/.test(prefix))
  throw Error('Expected an immutable schema-rs commit and a relative engine prefix')
const paths = Object.keys(files)
for (const path of paths) {
  if (!(path==='web/block-metadata.json' || /^src\/(?:[\w-]+\/)*[\w-]+\.(rs|json)$/.test(path)) || !/^[a-f0-9]{64}$/.test(files[path]))
    throw Error('Invalid engine lock entry: ' + path)
}
for (const need of ['src/engine.rs','src/show.rs','src/performance.rs','src/scenic.rs','src/wire.rs','web/block-metadata.json']) {
  if (!files[need]) throw Error('Missing engine input: ' + need)
}
console.log('Checking schema-rs',candidate ? branch : 'locked',revision)
const existing = !candidate && existsSync('headless')
const stage = existing ? null : await mkdtemp('.engine-')
const root = existing ? 'headless' : join(stage,'headless')
if (candidate) console.log('Testing in', stage)
const absent = []
async function download(path) {
  const url = 'https://raw.githubusercontent.com/domjancik/schema-rs/' + revision + '/' + prefix + path
  for (let attempt=1; ; attempt++) {
    try {
      const res = await fetch(url, {redirect:'error', signal:AbortSignal.timeout(30000)})
      if (res.status === 404 && candidate) return null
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
    const source=missing ? await download(path) : await readFile(file,'utf8')
    if (source===null) {
      absent.push(path)
      continue
    }
    const body=source.replaceAll('\r\n','\n')
    const hash=createHash('sha256').update(body).digest('hex')
    if (candidate) files[path]=hash
    else if (hash !== files[path])
      throw Error('Unexpected engine content at ' + path + '. Check the pin and move stale headless/ aside.')
    if (missing) {
      await mkdir(dirname(file), {recursive:true})
      await writeFile(file,body,{flag:'wx'})
    }
  }
}
await Promise.all(Array.from({length:5},worker))
if (absent.length) throw Error('Engine is missing '+absent.sort().join(', ')+'. Studio unchanged.')
if (candidate) {
  const {validateAndUpdate} = await import('./validate-engine.mjs')
  const sorted=Object.fromEntries(Object.keys(files).sort().map(path=>[path,files[path]]))
  await validateAndUpdate({action,stage,original,tip,lock:{branch,revision,prefix,files:sorted}})
} else if (!existing) {
  await rename(root,'headless')
  await rmdir(stage)
}
console.log('Verified schema-rs',revision,Object.keys(files).length,'files')
