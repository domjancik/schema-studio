const path=require('node:path'),http=require('node:http'),fs=require('node:fs')
module.exports=function serve(port){
return http.createServer((req,res)=>{
let f=new URL(req.url,'http://127.0.0.1').pathname.slice(1)||'index.html'
if(!['index.html','studio.js','studio_bg.wasm','capture.js','schema-logo-dark-512.png'].includes(f))return res.writeHead(404).end()
res.setHeader('content-type',f.endsWith('.wasm')?'application/wasm':f.endsWith('.js')?'text/javascript':f.endsWith('.png')?'image/png':'text/html')
fs.createReadStream(path.join(__dirname,'web',f)).on('error',()=>res.writeHead(404).end()).pipe(res)
}).listen(port,'127.0.0.1')}
if(require.main===module){module.exports(8751);console.log('http://127.0.0.1:8751/')}
