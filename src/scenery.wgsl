struct Camera { vp:mat4x4f, eye:vec4f }
struct Material { base:vec4f, emission:vec4f, surface:vec4f, extra:vec4f }
@group(0) @binding(0) var<uniform> cam: Camera;
@group(0) @binding(1) var<uniform> mat: Material;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var albedo: texture_2d<f32>;
@group(0) @binding(4) var rough: texture_2d<f32>;
@group(0) @binding(5) var glow: texture_2d<f32>;
@group(0) @binding(6) var normals: texture_2d<f32>;
@group(0) @binding(7) var occlusion: texture_2d<f32>;
struct Out { @builtin(position) pos:vec4f, @location(0) world:vec3f, @location(1) n:vec3f, @location(2) uv:vec2f, @location(3) color:vec4f }
@vertex fn vs(@location(0) p:vec3f,@location(1) n:vec3f,@location(2) uv:vec2f,@location(3) c:vec4f)->Out{
  return Out(cam.vp*vec4f(p,1.),p,n,uv,c);
}
@fragment fn fs(i:Out,@builtin(front_facing) front:bool)->@location(0) vec4f{
  let tex=textureSample(albedo,samp,i.uv);
  let base=mat.base*i.color*vec4f(pow(tex.rgb,vec3f(2.2)),tex.a);
  let mr=textureSample(rough,samp,i.uv).bg*mat.surface.xy;
  let em=pow(textureSample(glow,samp,i.uv).rgb,vec3f(2.2))*mat.emission.xyz;
  let bump=textureSample(normals,samp,i.uv).xyz*2.-1.;
  let ao=mix(1.,textureSample(occlusion,samp,i.uv).r,mat.extra.y);
  let dx=dpdx(i.world);let dy=dpdy(i.world);let u=dpdx(i.uv);let v=dpdy(i.uv);
  if (base.a<mat.surface.z||(!front && mat.extra.z==0.)){discard;}
  var n=normalize(select(cross(dy,dx),i.n*select(-1.,1.,front),dot(i.n,i.n)>0.0001));
  let det=u.x*v.y-u.y*v.x;
  if(mat.extra.x>0. && abs(det)>1e-10){
    let t=normalize((dx*v.y-dy*u.y)/det);
    let b=normalize((dy*u.x-dx*v.x)/det);
    n=normalize(n*bump.z+(t*bump.x+b*bump.y)*mat.extra.x);
  }
  let l=normalize(vec3f(-.38,.86,.48));
  let h=normalize(l+normalize(cam.eye.xyz-i.world*cam.eye.w));
  let spec=pow(max(0.,dot(h,n)),mix(100.,3.,mr.y))*(1.-.77*mr.y);
  let diffuse=base.rgb*(.22+.14*n.y+.55*max(0.,dot(n,l)))*(1.-.42*mr.x);
  let rgb=select((diffuse+spec*mix(vec3f(.04),base.rgb,mr.x))*ao+em,base.rgb,mat.emission.w>0.);
  return vec4f(pow(max(rgb,vec3f(0.)),vec3f(1./2.2)),select(1.,base.a,mat.surface.w>0.));
}
