// Exercise an isolated browser origin and real Studio touch controls.
const {test}=require('node:test')
const assert=require('node:assert/strict')
const {chromium}=require('playwright-core')
const {once}=require('node:events')
const serve=require('../serve.cjs')

test('project folders survive reload without numbered saves',{timeout:45000},async t=>{
  const server=serve(0)
  t.after(()=>server.close())
  await once(server,'listening')
  const url='http://127.0.0.1:'+server.address().port+'/'
  const browser=await chromium.launch({channel:'chrome'})
  t.after(()=>browser.close())
  const page=await browser.newPage({viewport:{width:390,height:844},hasTouch:true,serviceWorkers:'block'})
  await page.route('**/*',r=>r.request().url().startsWith(url)?r.continue():r.abort())
  page.on('pageerror',e=>console.error(e.message))
  const state=()=>page.evaluate(()=>JSON.parse(document.querySelector('#studio').dataset.state||'{}'))
  const wait=key=>page.waitForFunction(key=>JSON.parse(document.querySelector('#studio').dataset.state||'{}').hits?.some(h=>h.key===key),key,{timeout:6000})
  const tap=async key=>{
    await wait(key)
    const {r}=(await state()).hits.find(h=>h.key===key)
    await page.touchscreen.tap(r.x+r.w/2,r.y+r.h/2)
  }
  await page.goto(url+'?inspect=1')
  try{
    await tap('open:Projects')
    await wait('projects:copy')
    assert.ok(!(await state()).hits.some(h=>h.key.startsWith('slot:')))
    await tap('savecontent')
    await tap('save')
    await wait('projects:0')
    const exportBundle=async()=>{
      const pending=page.waitForEvent('download',{timeout:5000})
      await tap('saveexport')
      const file=await pending
      const value=JSON.parse(await require('node:fs/promises').readFile(await file.path(),'utf8'))
      assert.equal(value.project.output.enabled,false)
      assert.equal(Object.keys(value.assets.stacks).length,1)
      return value.project.authoring.schema_project_id
    }
    const first=await exportBundle()
    await tap('projects:copy')
    await wait('projects:1')
    const copy=await exportBundle()
    assert.ok(first && copy && first!==copy)
    const rows=await page.evaluate(()=>Object.entries(localStorage).filter(([k])=>k.startsWith('schema-folder:saves/projects/')))
    assert.equal(rows.length,2)
    for(const [key,value] of rows){
      const files=JSON.parse(value)
      const manifest=JSON.parse(atob(files['schema.json']))
      assert.equal(key,'schema-folder:saves/projects/'+manifest.id)
      assert.ok([first,copy].includes(manifest.id))
      assert.equal(Object.keys(manifest.stacks).length,1)
      const editor=JSON.parse(atob(files['studio/editor.json']))
      assert.ok(editor.layout && !editor.doc && !editor.project)
    }
    await page.reload()
    await tap('open:Projects')
    await wait('projects:1')
    await tap('projects:0')
    await tap('projects:0')
    await page.waitForFunction(()=>JSON.parse(document.querySelector('#studio').dataset.state).notice==='Project opened')
    assert.equal(await page.evaluate(()=>localStorage.getItem('atelier-session-1')),null)
    // Upgrade a pre-folder save and verify that repeated refreshes are idempotent.
    const editor=JSON.parse(Buffer.from(JSON.parse(rows[0][1])['studio/editor.json'],'base64'))
    const project=structuredClone(require('../assets/matrix-seed.json'))
    project.name='Legacy wash'
    const stack=project.content['fixture-1'][0]
    // The red wash is driven by the old MapTo. The next wash continues animating.
    stack.root.children[0].properties.Color='#ff0000'
    stack.root.drivers.Value={id:2,behavior:'Modify.Value.MapTo',
      properties:{Minimum:1,Maximum:1},children:[{id:3,behavior:'Create.Value',properties:{Value:0.4}}]}
    const flash={name:'Tempo',root:{id:1,behavior:'Create.Color.Flash.BPM',properties:{BPM:114},
      drivers:{BPM:{id:2,behavior:'Create.Value',properties:{Value:0.7}}},driver_ranges:{BPM:[90,160]}}}
    const controls=[{id:1,name:'Map limit',links:[{fixture:'fixture-1',layer:0,node:2,
      behavior:'Modify.Value.MapTo',field:'prop:Maximum',bounds:[0,1],home:1}]}]
    const show={controls,current:null,managed:[],manual:{},cues:[
      {name:'Red',mask:15,fade:0,follow:0,controls,items:{'fixture-1':stack}}]}
    const legacy=JSON.stringify({layout:editor.layout,doc:{fixture:'fixture-1',layer:0,selection:1,route:[],project,show},library:[flash],undo:[],history:[]})
    await page.evaluate(v=>localStorage.setItem('atelier-session-2',v),legacy)
    await page.reload()
    await tap('open:Projects')
    await wait('projects:2')
    await tap('projects:refresh')
    await wait('projects:2')
    const migration=await page.evaluate(()=>({
      original:localStorage.getItem('atelier-session-2'),
      converted:JSON.parse(localStorage.getItem('atelier-session-2-converted')),
      keys:Object.keys(localStorage).filter(k=>k.startsWith('schema-folder:saves/projects/'))
    }))
    assert.equal(migration.original,legacy)
    assert.equal(migration.keys.length,3)
    if(process.env.STUDIO_PROJECT_SCREENSHOT){
      await page.screenshot({path:process.env.STUDIO_PROJECT_SCREENSHOT})
    }
    const migratedKey='schema-folder:saves/projects/'+migration.converted
    assert.ok(migration.keys.includes(migratedKey))
    const files=await page.evaluate(k=>JSON.parse(localStorage.getItem(k)),migratedKey)
    const read=path=>JSON.parse(Buffer.from(files[path],'base64'))
    const map=read('content/init.json')['fixture-1'][0].root.drivers.Value
    assert.equal(map.behavior,'Modify.Value.Map')
    assert.equal(map.properties['Source Min'],0)
    assert.equal(map.properties['Source Max'],1)
    const tempo=read('stacks/'+read('schema.json').stacks.Tempo).root
    assert.equal(tempo.behavior,'Create.Color.Flash')
    assert.equal(tempo.properties.Mode,1)
    assert.equal(tempo.properties.BPM,114)
    assert.deepEqual(tempo.driver_ranges.BPM,[90,160])
    const savedShow=read('shows/main.json')
    for(const item of [savedShow,savedShow.cues[0]]){
      assert.equal(item.controls[0].links[0].behavior,'Modify.Value.Map')
      assert.equal(item.controls[0].links[0].field,'prop:Maximum')
    }
    assert.equal(savedShow.cues[0].items['fixture-1'].root.drivers.Value.behavior,'Modify.Value.Map')
    assert.equal(read('config/outputs.json').enabled,false)
    await tap('projects:2')
    await tap('projects:2')
    await page.waitForFunction(()=>JSON.parse(document.querySelector('#studio').dataset.state).notice==='Project opened')
    await page.waitForFunction(()=>{
      const {channels}=JSON.parse(document.querySelector('#studio').dataset.state)
      return channels?.slice(0,3).join() === '255,0,0'
    },null,{timeout:6000})
    const initial=(await state()).channels.slice(3,6)
    await page.waitForFunction(previous=>{
      const {channels}=JSON.parse(document.querySelector('#studio').dataset.state)
      return channels.slice(0,3).join()==='255,0,0' && channels.slice(3,6).join()!==previous
    },initial.join(),{timeout:6000})
    assert.equal(await page.evaluate(()=>localStorage.getItem('atelier-session-2')),legacy)
  }catch(e){
    const s=await state()
    console.error(s.notice,s.error,s.hits?.map(h=>h.key).join(' '))
    throw e
  }
})
