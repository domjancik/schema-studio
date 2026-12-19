struct Data { inverse:mat4x4f, eye:vec4f, lamps:array<vec4f,32>, colors:array<vec4f,32> }
@group(0) @binding(0) var<uniform> scene:Data;
@group(0) @binding(1) var<storage,read_write> accum:array<vec4f>;
@group(0) @binding(2) var result:texture_storage_2d<rgba8unorm,write>;
var<private> state:u32;
fn random()->f32{state=state*1664525u+1013904223u;return f32(state>>8u)/16777216.;}
struct Hit{t:f32,normal:vec3f,emission:vec3f,albedo:vec3f}
fn intersect(o:vec3f,d:vec3f)->Hit{
 var h=Hit(1e7,vec3f(0.,1.,0.),vec3f(.008,.012,.027),vec3f(0.));
 if(d.y < -1e-7 && o.y>scene.colors[0].w){
   let t=(scene.colors[0].w-o.y)/d.y;
   if(t>.001&&t<h.t){h=Hit(t,vec3f(0.,1.,0.),vec3f(0.),vec3f(.62,.73,.88));}
 }
 for(var j=0u;j<32u;j++){
 let q=o-scene.lamps[j].xyz;let v=dot(q,d);let k=v*v-dot(q,q)+.04;
 if(k>0.){let u=-v-sqrt(k);if(u>.001&&u<h.t){h=Hit(u,normalize(q+d*u),scene.colors[j].rgb*3.,vec3f(0.));}}
 }
 return h;
}
fn direct(x:vec3f,n:vec3f)->vec3f{
 let i=u32(random()*32.);
 let l=scene.lamps[i].xyz-x;
 let wi=normalize(l);
 let shadow=intersect(x,wi);
 if(shadow.t+0.22<length(l)){return vec3f(0.);}
 return 8.*scene.colors[i].rgb*max(0.,dot(n,wi))/max(.1,dot(l,l));
}
@compute @workgroup_size(8,8)
fn main(@builtin(global_invocation_id) id:vec3u){
 let size=textureDimensions(result);
 if(any(id.xy>=size)){return;}
 let i=id.y*size.x+id.x;
 state=i*1907791u+u32(scene.eye.w)*1779321u+1u;
 let uv=(vec2f(id.xy)+vec2f(random(),random()))/vec2f(size);
 let w=scene.inverse*vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),.5,1.);
 var o=scene.eye.xyz;
 var d=normalize(w.xyz/w.w-o);
 // The unused lamp padding carries the projection flag.
 if(scene.lamps[0].w==0.){
   let origin=scene.inverse*vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.);
   o=origin.xyz/origin.w;
   d=normalize(w.xyz/w.w-o);
 }
 var rgb=vec3f(0.);var weight=vec3f(1.);
 for(var bounce=0;bounce<2;bounce++){
 let h=intersect(o,d);rgb+=weight*h.emission;
 if(h.albedo.x==0.){break;}
 o+=d*h.t+h.normal*.002;weight*=h.albedo;
 rgb+=weight*direct(o,h.normal);
 let z=random()*2.-1.;let phi=random()*6.2831853;
 d=normalize(h.normal+vec3f(cos(phi)*sqrt(1.-z*z),z,sin(phi)*sqrt(1.-z*z)));
 }
 let mean=(accum[i].rgb*scene.eye.w+rgb)/(scene.eye.w+1.);
 accum[i]=vec4f(mean,1.);
 textureStore(result,vec2i(id.xy),vec4f(pow(mean/(mean+1.),vec3f(.4545)),1.));
}
