// Only these assets may be served. No project files, engine sources or local saves.
import {readFile, writeFile, mkdir, copyFile} from 'node:fs/promises'
import {createHash} from 'node:crypto'
import {join} from 'node:path'
const [channel, commit, out] = process.argv.slice(2)
if (!['preview','stable'].includes(channel) || !/^[0-9a-f]{40}$/.test(commit) || !out)
  throw Error('Usage: node release/site.mjs preview|stable <commit> <new-directory>')
const {revision} = JSON.parse(await readFile('engine.lock.json','utf8'))
const wasm = await readFile('web/studio_bg.wasm')
if (!WebAssembly.validate(wasm)) throw Error('Invalid Studio WebAssembly module')
const title = 'Schéma Studio' + (channel==='preview' ? ' · Preview' : '')
const html = (await readFile('web/index.html','utf8')).replace('<title>Schéma Studio</title>','<title>'+title+'</title>')
if (!html.includes('<title>'+title+'</title>')) throw Error('Missing Studio title')
await mkdir(out)
await writeFile(join(out,'index.html'),html)
for(const file of ['vercel.json','capture.js','studio.js','studio_bg.wasm','schema-logo-dark-512.png'])
  await copyFile(join('web',file),join(out,file))
const notices = await Promise.all(['schema-rs','inter','space-grotesk','icons'].map(async name =>
  name+'\n'+await readFile('assets/'+name+'-license.txt','utf8')))
await writeFile(join(out,'notices.txt'),notices.join('\n\n'))
const version={channel, commit, engine:revision, wasm:createHash('sha256').update(wasm).digest('hex')}
await writeFile(join(out,'version.json'),JSON.stringify(version)+'\n')
console.log(version)
