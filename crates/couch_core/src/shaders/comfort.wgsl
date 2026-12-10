// Couch Bonbon comfort pass: runs after the UI pass, so it affects the whole frame.
#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput

@group(0) @binding(0) var screen_texture: texture_2d<f32>;
@group(0) @binding(1) var texture_sampler: sampler;

struct ComfortUniform {
    // x = gamma, y = brightness cap, z = night dim, w = blue-light reduction
    params: vec4<f32>,
}
@group(0) @binding(2) var<uniform> comfort: ComfortUniform;

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let src = textureSample(screen_texture, texture_sampler, in.uv);
    let gamma = comfort.params.x;
    let cap = comfort.params.y;
    let dim = comfort.params.z;
    let warm = comfort.params.w;

    // Work in display (sRGB-encoded) space so the controls behave like a TV's.
#ifdef ENCODED_SRGB
    var d = clamp(src.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
#else
    var d = linear_to_srgb(clamp(src.rgb, vec3<f32>(0.0), vec3<f32>(1.0)));
#endif
    d = pow(d, vec3<f32>(1.0 / gamma));
    // Blue-light reduction: attenuate blue strongly and green slightly (warm shift).
    d = d * vec3<f32>(1.0, 1.0 - 0.18 * warm, 1.0 - 0.65 * warm);
    // Night dimming: uniform scale.
    d = d * (1.0 - dim);
    // Brightness cap: limit the brightest channel, preserving hue.
    let m = max(d.r, max(d.g, d.b));
    if (m > cap) {
        d = d * (cap / m);
    }
#ifdef ENCODED_SRGB
    return vec4<f32>(d, src.a);
#else
    return vec4<f32>(srgb_to_linear(d), src.a);
#endif
}
