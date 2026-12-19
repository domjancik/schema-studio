struct Out { @builtin(position) pos: vec4f, @location(0) color: vec4f }
@vertex fn vs(@location(0) pos: vec4f, @location(1) color: vec4f) -> Out {
    return Out(pos, color);
}
@fragment fn fs(i: Out) -> @location(0) vec4f {return i.color;}
struct Pixel { @builtin(position) position:vec4f, @location(0) uv:vec2f, @location(1) rgb:vec3f }
@vertex fn pixel(@builtin(vertex_index) i:u32,@location(0) clip:vec4f,@location(1) color:vec4f,@location(2) radius:vec2f)->Pixel {
 let corners=array<vec2f,6>(vec2f(-1.,-1.),vec2f(1.,-1.),vec2f(1.,1.),vec2f(1.,1.),vec2f(-1.,1.),vec2f(-1.,-1.));
 let uv=corners[i];
 return Pixel(clip+vec4f(uv*clip.w*radius,-0.000015*clip.w,0.),uv,color.rgb);
}
@fragment fn lamp(i:Pixel)->@location(0) vec4f{
 let r=length(i.uv);
 let power=1.-smoothstep(.27,.37,r)+.26*pow(max(0.,1.-r),2.);
 return vec4f(i.rgb,power);
}
