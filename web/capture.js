// Keep one full snapshot in flight. Trace points are cheap and keep their
// engine timestamps even when presentation falls several frames behind.
const edits=[]
let ready=true, pending=false
let trail=[]
onmessage=({data})=>{
 if(data===null){
  ready=true
  if(pending)publish()
  return
 }
 edits.push(data)
}
const m=await import('./studio.js')
await m.default()
const interval=1000/60
let due=performance.now()+interval
function publish(){
 postMessage([m.snapshot(),trail])
 trail=[]
 ready=pending=false
}
function advance(){
 const late=performance.now()-due
 if(late>=0){
  // Skip obsolete deadlines, never run an unbounded catch-up loop on resume.
  const steps=1+Math.floor(late/interval)
  due+=steps*interval
  const point=m.sample(edits.length?'['+edits.join(',')+']':'',late,Math.min(15,steps))
  edits.length=0
  if(point){
   if(trail.length>=96)trail.shift()
   trail.push(point)
  }
  pending=true
  if(ready)publish()
 }
 setTimeout(advance,Math.max(1,due-performance.now()))
}
advance()
