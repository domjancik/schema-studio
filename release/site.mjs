// Only these assets may be served. No project files, engine sources or local saves.
import {readFile, writeFile, mkdir, copyFile} from 'node:fs/promises'
import {createHash} from 'node:crypto'
import {join} from 'node:path'
import shell from './shell.cjs'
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
const manifest = JSON.parse(await readFile('web/manifest.webmanifest','utf8'))
manifest.name = title
if (channel === 'preview') manifest.short_name = 'Studio Preview'
await writeFile(join(out,'manifest.webmanifest'), JSON.stringify(manifest,null,2)+'\n')
for(const file of ['vercel.json', ...Object.keys(shell.assets)]) {
  if (file !== 'index.html' && file !== 'manifest.webmanifest')
    await copyFile(join('web',file), join(out,file))
}
await writeFile(join(out,'sw.js'),shell.worker(out))
const notices = await Promise.all(['schema-rs','inter','space-grotesk','icons'].map(async name =>
  name+'\n'+await readFile('assets/'+name+'-license.txt','utf8')))
await writeFile(join(out,'notices.txt'),notices.join('\n\n'))
const version={channel, commit, engine:revision, wasm:createHash('sha256').update(wasm).digest('hex')}
await writeFile(join(out,'version.json'),JSON.stringify(version)+'\n')
console.log(version)
