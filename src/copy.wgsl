@group(0) @binding(0) var tex:texture_2d<f32>;
@group(0) @binding(1) var samp:sampler;
struct Out{@builtin(position) pos:vec4f,@location(0) uv:vec2f}
@vertex fn vs(@builtin(vertex_index) i:u32)->Out{
 let xy=vec2f(f32((i<<1u)&2u),f32(i&2u));
 return Out(vec4f(xy*vec2f(2,-2)+vec2f(-1,1),0,1),xy);
}
@fragment fn fs(in:Out)->@location(0) vec4f{return textureSample(tex,samp,in.uv);}
