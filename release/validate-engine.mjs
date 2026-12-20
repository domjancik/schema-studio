// Compile against the candidate in isolation. A failed update must leave
// both the developer's dependency and the last reproducible lock untouched.
import {execFileSync} from 'node:child_process'
import {cp, readFile, writeFile, rename} from 'node:fs/promises'
import {existsSync} from 'node:fs'
import {join, resolve} from 'node:path'

export async function validateAndUpdate({action,stage,original,tip,lock}) {
  for (const path of ['Cargo.toml','Cargo.lock','engine-local','src','assets','Examples']) {
    await cp(path,join(stage,path),{recursive:true,filter:src=>!/[\\/]target$/.test(src)})
  }
  const env={...process.env,CARGO_TARGET_DIR:resolve(process.env.CARGO_TARGET_DIR || 'target'),
    STUDIO_CANDIDATE:lock.revision}
  const cargo=(cmd,...args)=>execFileSync('cargo',[cmd,'--locked','--release',...args],
    {cwd:stage,stdio:'inherit',env})
  cargo('test','--lib','--quiet')
  cargo('check','--bin','atelier')
  cargo('check','--lib','--target','wasm32-unknown-unknown')
  if (action==='check') return
  if (tip()!==lock.revision || await readFile('engine.lock.json','utf8')!==original)
    throw Error('Engine branch or lock changed during verification. Run the update again.')
  const backup=join(stage,'previous')
  await writeFile(join(stage,'engine.lock.json'),JSON.stringify(lock,null,2)+'\n',{flag:'wx'})
  await writeFile(join(stage,'previous.lock.json'),original,{flag:'wx'})
  const hadEngine=existsSync('headless')
  if (hadEngine) await rename('headless',backup)
  try {
    await rename(join(stage,'headless'),'headless')
    try {
      await rename(join(stage,'engine.lock.json'),'engine.lock.json')
    } catch (err) {
      await rename('headless',join(stage,'headless'))
      throw err
    }
  } catch (err) {
    if (hadEngine) await rename(backup,'headless')
    throw err
  }
  console.log('Updated engine.lock.json. Previous inputs retained in',stage)
}
