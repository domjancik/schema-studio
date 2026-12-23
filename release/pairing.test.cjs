// Exercise the real WASM editor with a disposable Chrome profile. No LAN requests.
const {test}=require('node:test')
const assert=require('node:assert/strict')
const {chromium}=require('playwright-core')
const {once}=require('node:events')
const serve=require('../serve.cjs')
// The engine tests its real router against private listeners. Replay that 307
// on loopback here so we can also check the browser's fragment handling
// without exposing a test session on a physical network interface.
for(const entry of ['QR link','typed desktop address']) test('Phone pairing via '+entry+' requires an explicit sign-in', {timeout:45000}, async t=>{
 const server=serve(0)
 t.after(()=>server.close())
 await once(server,'listening')
 const url='http://127.0.0.1:'+server.address().port+'/'
 const pairing=url+'?inspect=1#connect=192.168.12.34:8787'
 let start=pairing
 if(entry==='typed desktop address'){
   const desktop=require('node:http').createServer((req,res)=>{
     res.writeHead(307,{Location:pairing,'Cache-Control':'no-store','Referrer-Policy':'no-referrer'}).end()
   }).listen(0,'127.0.0.1')
   t.after(()=>desktop.close())
   await once(desktop,'listening')
   start='http://127.0.0.1:'+desktop.address().port+'/'
 }
 const browser=await chromium.launch({channel:'chrome'})
 t.after(()=>browser.close())
 const page=await browser.newPage({viewport:{width:360,height:620},hasTouch:true})
 const outbound=[]
 await page.route('**/*',route=>{
   const req=route.request()
   if(req.url()===start||req.url().startsWith(url)||req.url().startsWith('blob:'))return route.continue()
   outbound.push(req.url())
   return route.abort()
 })
 await page.goto(start)
 assert.equal(await page.evaluate(()=>document.referrer),'')
 await page.waitForFunction(()=>document.querySelector('#studio').dataset.state)
 const state=()=>page.evaluate(()=>JSON.parse(document.querySelector('#studio').dataset.state))
 const s=await state()
 const button=s.hits.find(h=>h.key==='node:connect')
 assert.ok(button,JSON.stringify(s.hits.map(h=>h.key)))
 assert.equal(new URL(page.url()).hash,'')
 assert.equal(s.node.status,'Local')
 const r=button.r
 await page.touchscreen.tap(r.x+r.w/2,r.y+r.h/2)
 await page.waitForSelector('#typing[type=password]',{timeout:5000})
 const input=page.locator('#typing')
 assert.equal(await input.getAttribute('inputmode'),'numeric')
 await input.fill('0059')
 await page.keyboard.press('Escape')
 assert.deepEqual(outbound,[])
 assert.ok(!JSON.stringify(await page.evaluate(()=>Object.entries(localStorage))).includes('192.168.12.34'))
})
// Served from local files under the approved Preview origin. All API traffic
// goes to the real embedded server on loopback, with normal Chrome CORS.
if(process.env.STUDIO_TEST_DESKTOP) test('web client pairs with the running desktop session', {timeout:50000},async t=>{
 const host=process.env.STUDIO_TEST_DESKTOP
 assert.match(host,/^http:\/\/127\.0\.0\.1:\d+$/)
 const site=process.env.STUDIO_TEST_SITE
 assert.ok(!site||['https://schema-preview.domj.net','https://schema-studio.domj.net'].includes(site))
 const origin=site||'https://schema-preview.domj.net'
 const path=require('node:path')
 const {assets}=require('./shell.cjs')
 const browser=await chromium.launch({channel:'chrome'})
 t.after(()=>browser.close())
 const context=await browser.newContext({viewport:{width:390,height:760},hasTouch:true,serviceWorkers:'block'})
 const page=await context.newPage()
 const cdp=await context.newCDPSession(page)
 const {targetInfo:{browserContextId}}=await cdp.send('Target.getTargetInfo')
 await cdp.send('Browser.grantPermissions',{origin,browserContextId,permissions:['localNetworkAccess','loopbackNetwork']})
 const requests=[]
 await context.route('**/*',route=>{
   const req=route.request()
   const url=new URL(req.url())
   const file=url.pathname.slice(1)||'index.html'
   if(site && url.origin===site)return route.continue()
   if(url.origin===origin && Object.hasOwn(assets,file))
     return route.fulfill({path:path.join(__dirname,'../web',file),contentType:assets[file]})
   if(url.origin===host){
     requests.push([req.method(),url.pathname])
     return route.continue()
   }
   return route.abort()
 })
 page.on('console',m=>{if(m.type()==='error') console.error(m.text())})
 page.on('requestfailed',req=>console.log(req.url(),req.failure()))
 page.on('pageerror',e=>console.error(e.message))
 await page.goto(origin+'/?inspect=1#connect=192.168.2.2:8787')
 const state=()=>page.evaluate(()=>JSON.parse(document.querySelector('#studio').dataset.state))
 const tap=async key=>{
   await page.waitForFunction(key=>JSON.parse(document.querySelector('#studio').dataset.state||'{}').hits?.some(h=>h.key===key),key,{timeout:5000})
   const {r}=(await state()).hits.find(h=>h.key===key)
   await page.touchscreen.tap(r.x+r.w/2,r.y+r.h/2)
 }
 const fill=async value=>{
   const input=page.locator('#typing:visible')
   await input.fill(value,{timeout:4000})
   await input.press('Enter')
   await page.waitForSelector('#typing:visible',{state:'hidden',timeout:4000})
 }
 await tap('field:nodeurl')
 await fill(host)
 await tap('node:connect')
 await fill('0042')
 async function waitStatus(status){
   try{
     await page.waitForFunction(value=>JSON.parse(document.querySelector('#studio').dataset.state).node.status===value,status,{timeout:8500})
   }catch(e){ console.error((await state()).node,requests);throw e }
 }
 await waitStatus('Connected')
 const {node}=await state()
 assert.equal(node.write,true)
 assert.ok(node.frame>0)
 assert.equal(node.supported,true)
 assert.ok(node.recipes>0)
 for(const endpoint of ['/api/catalog','/api/recipes'])
   assert.equal(requests.filter(([method,url])=>method==='GET'&&url===endpoint).length,1)
 await tap('node:vault:history')
 const hasControl=key=>page.waitForFunction(key=>JSON.parse(document.querySelector('#studio').dataset.state).hits.some(h=>h.key===key),key,{timeout:5000})
 await hasControl('node:vault:create')
 await tap('node:vault:perform')
 await hasControl('node:vault:arm')
 await tap('node:vault:edit')
 if(!site){
   const colors=[]
   page.on('request', req=>{
     if(req.method()!=='POST'||req.url()!==host+'/api/preview')return
     const {command,action}=req.postDataJSON()
     if(action==='update'&&command.type==='set_property'&&command.key==='Color')colors.push(command.value)
   })
   const touch=(type,points)=>cdp.send('Input.dispatchTouchEvent',{type,touchPoints:points})
   const center=async key=>{
     await hasControl(key)
     const {r}=(await state()).hits.findLast(h=>h.key===key)
     return {x:r.x+r.w/2,y:r.y+r.h/2}
   }
   try{
     for(const key of ['node:pull','node:accept','node:preview','node:arm'])await tap(key)
     await hasControl('node:stop')
     await touch('touchStart',[await center('open:Stack')])
     await hasControl('dial:child')
     await touch('touchEnd',[])
     await tap('dial:child')
     await hasControl('dial:color')
     await tap('dial:next')
     // The first wash starts at #9f78ff. Wait for Red (159), after Hue.
     await page.waitForFunction(()=>JSON.parse(document.querySelector('#studio').dataset.state).hits.some(h=>h.key==='dial:turn'&&JSON.stringify(h).includes('159')),null,{timeout:3000})
     const at=await center('dial:turn')
     const before=await state()
     await touch('touchStart',[at])
     for(const dx of [24,52]){
       const response=page.waitForResponse(r=>r.url()===host+'/api/preview'&&r.request().postDataJSON()?.action==='update',{timeout:4000})
       await touch('touchMove',[{...at,x:at.x+dx}])
       assert.equal((await response).status(),200)
       assert.equal((await state()).commands,before.commands)
     }
     assert.ok(new Set(colors).size>=2)
     const restored=page.waitForResponse(r=>r.url()===host+'/api/preview'&&r.request().postDataJSON()?.action==='update',{timeout:4000})
     await touch('touchCancel',[])
     const reply=await restored
     assert.equal(reply.status(),200)
     assert.equal(reply.request().postDataJSON().command.stack.root.children[0].properties.Color,'#9f78ff')
     assert.equal((await state()).commands,before.commands)
     await tap('dial:close')
     await tap('node:changes')
     await hasControl('node:vault:draft')
     await tap('node:stop')
     await hasControl('node:preview')
   }catch(e){
     const s=await state()
     console.error(s.node,s.hits.map(h=>h.key).join(' '),s.hits.find(h=>h.key==='dial:turn'),colors)
     throw e
   }
 }
 await tap('node:disconnect')
 await waitStatus('Local')
 assert.ok(requests.some(([m,path])=>m==='POST'&&path==='/api/remote/logout'))
 assert.ok(!JSON.stringify(await page.evaluate(()=>Object.entries(localStorage))).includes(host))
})
