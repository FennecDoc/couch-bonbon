// "A Bonbon Game" splash: a lamplit background and up to 20 pieces of artwork, back to
// front. Colours are mixed as display values, as in the drawing, and turned into light
// at the end. Plain WGSL (no imports): location 0 is the UV of Bevy's UI vertex output.

struct Layer {
    // stage position -> the part's own units: columns of a 2 x 2 matrix, then an offset
    m: vec4<f32>,
    // xy = offset, z = opacity, w = kind (0 picture, 1 cushion, 2 pink, 3 mint)
    t: vec4<f32>,
    // the part's box in its own units: x, y, width, height
    rect: vec4<f32>,
    // the same box in the atlas, 0 to 1
    uv: vec4<f32>,
    // x = mip level, yz = cos and sin of how far a sweet has turned
    extra: vec4<f32>,
}

struct Splash {
    // xy = window size in pixels, z = pixels per stage unit, w = number of layers
    screen: vec4<f32>,
    // x = light, y = cover (1 hides the game, 0 shows it)
    fade: vec4<f32>,
    // the cushion's top edge, 64 points from x = -200 to 200
    dent: array<vec4<f32>, 16>,
    layers: array<Layer, 20>,
}

@group(1) @binding(0) var<uniform> splash: Splash;
@group(1) @binding(1) var atlas: texture_2d<f32>;
@group(1) @binding(2) var atlas_sampler: sampler;

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

fn dent_at(x: f32) -> f32 {
    let f = clamp((x + 200.0) / 400.0, 0.0, 1.0) * 63.0;
    let i = u32(f);
    let j = min(i + 1u, 63u);
    return mix(splash.dent[i / 4u][i % 4u], splash.dent[j / 4u][j % 4u], fract(f));
}

// Colour and opacity both run between the stops, as in SVG.
fn lamp(d: f32) -> vec4<f32> {
    let a = vec4<f32>(0.4784, 0.3333, 0.1882, 0.80);
    let b = vec4<f32>(0.2902, 0.2275, 0.2275, 0.60);
    let c = vec4<f32>(0.0941, 0.1059, 0.1490, 0.0);
    return select(mix(b, c, clamp((d - 0.45) / 0.55, 0.0, 1.0)), mix(a, b, d / 0.45), d < 0.45);
}

// A sweet's body: `mask` has the stripes in red and the shape in alpha. `p` is measured
// from the sweet's middle with "up" kept up, so the light stays at the top left.
fn sweet(mask: vec4<f32>, p: vec2<f32>, kind: f32, pixel: f32) -> vec4<f32> {
    let is_mint = kind > 2.5;
    let bright = select(vec3<f32>(1.0, 0.5255, 0.6510), vec3<f32>(0.5490, 0.9216, 0.8392), is_mint);
    let middle = select(vec3<f32>(0.9333, 0.3725, 0.5216), vec3<f32>(0.2471, 0.7647, 0.6745), is_mint);
    let dark = select(vec3<f32>(0.7882, 0.2314, 0.4000), vec3<f32>(0.1294, 0.5608, 0.5020), is_mint);
    let d = distance(p, vec2<f32>(-20.16, -36.96)) / 142.8;
    var c = select(mix(middle, dark, clamp((d - 0.55) / 0.45, 0.0, 1.0)), mix(bright, middle, d / 0.55), d < 0.55);
    c = c * (mask.a - mask.r) + vec3<f32>(1.0, 0.9608, 0.8902) * mask.r;
    // the shaded underside
    let s = clamp((p.x + 90.0) / 180.0, 0.0, 1.0);
    let r = 1.0 - s;
    let edge = 26.0 * r * r * r + 174.0 * r * r * s + 168.0 * r * s * s + 4.0 * s * s * s;
    let shade = 0.28 * smoothstep(-pixel, pixel, p.y - edge);
    return vec4<f32>(mix(c, dark * mask.a, shade), mask.a);
}

@fragment
fn fragment(@builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let pixels = (uv - 0.5) * splash.screen.xy;
    let p = pixels / splash.screen.z + vec2<f32>(960.0, 540.0);

    var c = vec3<f32>(0.0784, 0.0863, 0.1216);
    let glow = lamp(length((p - vec2<f32>(960.0, 500.0)) / vec2<f32>(900.0, 560.0)));
    c = mix(c, glow.rgb, glow.a);
    let shadow = 0.7 * max(1.0 - length((p - vec2<f32>(960.0, 699.24)) / vec2<f32>(470.0, 34.0)), 0.0);
    c = mix(c, vec3<f32>(0.0196, 0.0235, 0.0392), shadow);

    let count = u32(splash.screen.w);
    for (var i = 0u; i < count; i++) {
        let layer = splash.layers[i];
        var q = layer.m.xy * p.x + layer.m.zw * p.y + layer.t.xy;
        let own = q;
        if layer.t.w == 1.0 {
            // Push the top of the cushion down and squeeze the plain part below it.
            let d = dent_at(q.x);
            let top = q.y - d;
            let hinge = 64.0;
            q.y = select(108.0 - (108.0 - q.y) * (108.0 - hinge) / max(108.0 - hinge - d, 1.0), top, top < hinge);
        }
        let at = (q - layer.rect.xy) / layer.rect.zw;
        if any(at < vec2<f32>(0.0)) || any(at > vec2<f32>(1.0)) {
            continue;
        }
        var s = textureSampleLevel(atlas, atlas_sampler, layer.uv.xy + at * layer.uv.zw, layer.extra.x);
        if layer.t.w >= 2.0 {
            let turn = layer.extra.yz;
            let upright = vec2<f32>(turn.x * own.x - turn.y * own.y, turn.y * own.x + turn.x * own.y);
            s = sweet(s, upright, layer.t.w, layer.extra.w);
        }
        s = s * layer.t.z;
        c = s.rgb + c * (1.0 - s.a);
    }

    // A touch of noise hides steps in the dark gradient; none in pure black.
    let noise = fract(52.9829189 * fract(dot(position.xy, vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
    c = max(c * splash.fade.x + noise / 255.0 * min(splash.fade.x * 4.0, 1.0), vec3<f32>(0.0));
    return vec4<f32>(srgb_to_linear(c), splash.fade.y);
}
