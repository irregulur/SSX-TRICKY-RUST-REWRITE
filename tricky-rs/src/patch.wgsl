// The terrain patches' two passes as the GS blends them (row G8q, see src/patchmat.rs).
#import bevy_pbr::forward_io::VertexOutput

@group(2) @binding(0) var tex: texture_2d<f32>;
@group(2) @binding(1) var samp: sampler;
@group(2) @binding(2) var lightmap: texture_2d<f32>;
@group(2) @binding(3) var lm_samp: sampler;

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3(2.4));
    return select(hi, lo, c <= vec3(0.04045));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // the texel as stored (the textured pass: modulated by 0x80, the colour itself)
    let t = textureSample(tex, samp, in.uv);
#ifdef VERTEX_UVS_B
    // the patch's lightmap page sampled per pixel, bilinear, as the GS second pass does
    let l = textureSample(lightmap, lm_samp, in.uv_b);
#else
    let l = vec4(0.0, 0.0, 0.0, 128.0 / 255.0);
#endif
    // the lightmap pass's blend, ALPHA_2 0x81: ((Cd - Cs) * As) >> 7, clamped 0..255 (COLCLAMP 1); in 0..1 units
    let c = clamp((t.rgb - l.rgb) * l.a * (255.0 / 128.0), vec3(0.0), vec3(1.0));
    // the frame buffer goes to the screen as it is: its bytes are the picture's sRGB
    return vec4(srgb_to_linear(c), 1.0);
}
