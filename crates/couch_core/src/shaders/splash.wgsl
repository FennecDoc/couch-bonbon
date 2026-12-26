// "A Bonbon Game" splash: a lamplit background and up to 20 pieces of artwork, back to
// front. Colours are mixed as display values, as in the drawing, and turned into light
// at the end. Plain WGSL (no imports): location 0 is the UV of Bevy's UI vertex output.

struct Layer {
    // stage position -> the part's own units: columns of a 2 x 2 matrix, then an offset
    m: vec4<f32>,
    // xy = offset, z = opacity, w = kind (0 picture, 1 cushion, 2 body, 3 right wrapper end,
    // 4 left wrapper end, 5 shadow)
    t: vec4<f32>,
    // the part's box in its own units: x, y, width, height
    rect: vec4<f32>,
    // the same box in the atlas, 0 to 1
    uv: vec4<f32>,
    // x = mip level, yz = cos and sin of how far a sweet has turned, w = 1 for mint
    extra: vec4<f32>,
}

struct Splash {
    // xy = window size in pixels, z = pixels per stage unit, w = number of layers
    screen: vec4<f32>,
    // x = light, y = cover (1 hides the game, 0 shows it), z = where the glint is, w = its strength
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

// --- The sweets' foil. The same relief and the same small photo studio as in
// docs/brand/source/foil.py, which draws the logo: change both together.

const BUMP: f32 = 0.8;

fn ramp(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn to_display(c: vec3<f32>) -> vec3<f32> {
    let bright = 0.62 + (1.0 - exp(-(c - 0.62) / 0.38)) * 0.38;
    return pow(clamp(select(c, bright, c > vec3<f32>(0.62)), vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
}

// What foil of this colour shows when it faces along `n` (x right, y down, z towards us).
// `glint` is a bar of light passing by.
fn foil(n: vec3<f32>, tint: vec3<f32>, gloss: f32, glint: f32) -> vec3<f32> {
    let nz = clamp(n.z, 0.0, 1.0);
    let rx = 2.0 * nz * n.x;
    let ry = -2.0 * nz * n.y;
    let sky = 0.20 + 0.40 * ramp(-0.10, 0.95, ry);
    let ground = 0.46 * ramp(-0.12, -0.80, ry) * (1.0 - 0.45 * ramp(-0.80, -1.0, ry));
    let h = (ry + 0.12 + 0.10 * rx) / 0.17;
    let around = (sky + ground) * (1.0 - 0.44 * exp(-h * h));
    let key = ramp(-1.0, -0.78, rx) * ramp(0.12, -0.14, rx) * ramp(0.40, 0.63, ry) * ramp(1.07, 0.86, ry);
    let rim = pow(ramp(0.62, 0.99, rx), 1.6) * ramp(-0.55, -0.05, ry) * ramp(0.62, 0.10, ry);
    let low = exp(-((rx + 0.72) * (rx + 0.72) + (ry + 0.58) * (ry + 0.58)) / 0.05);
    let lights = (2.3 * key + 0.85 * rim + 0.35 * low + glint) * gloss;
    let amber = mix(vec3<f32>(1.0), vec3<f32>(1.0, 0.80, 0.52), clamp(ground * 1.6, 0.0, 1.0));
    let edge = pow(1.0 - nz, 4.0) * around * 0.55;
    return tint * (around * amber * 1.75 + lights * 0.62 + 0.035)
        + (lights * 0.42 + edge) * (0.35 + 0.65 * sqrt(tint));
}

fn colour_of(mint: bool) -> vec3<f32> {
    return pow(select(vec3<f32>(0.9490, 0.2784, 0.4353), vec3<f32>(0.1843, 0.7608, 0.6588), mint), vec3<f32>(2.2));
}

fn turned(n: vec3<f32>, turn: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(turn.x * n.x - turn.y * n.y, turn.y * n.x + turn.x * n.y, n.z);
}

// A sweet's body. `s` has its bumps in red and green, the silver stripes in blue, all times
// the shape in alpha; `p` is measured from its middle and turns with it.
fn sweet_body(s: vec4<f32>, p: vec2<f32>, mint: bool, turn: vec2<f32>, glint: f32) -> vec4<f32> {
    if s.a < 0.004 {
        return vec4<f32>(0.0);
    }
    let relief = s.rgb / s.a;
    // Round like a pillow.
    let size = vec2<f32>(79.0, 63.0);
    let u = max(abs(p / size), vec2<f32>(1e-4));
    let r = clamp(pow(pow(u.x, 2.25) + pow(u.y, 2.25), 1.0 / 2.25), 1e-4, 1.0);
    let out = normalize(sign(p) * pow(u, vec2<f32>(1.25)) / size + vec2<f32>(1e-9));
    let lean = min(pow(r, 1.55), 0.995);
    let n = normalize(vec3<f32>(out * lean + (relief.xy - 0.5) * 2.0 * BUMP, sqrt(1.0 - lean * lean)));
    let silver = pow(vec3<f32>(0.9843, 0.9451, 0.8941), vec3<f32>(2.2));
    let tint = mix(colour_of(mint), silver, clamp(relief.z, 0.0, 1.0));
    let twist = p.y / 16.0;
    let pinch = 1.0 - 0.45 * ramp(0.80, 1.0, u.x) * exp(-twist * twist);
    return vec4<f32>(to_display(foil(turned(n, turn), tint, 1.0, glint) * pinch) * s.a, s.a);
}

// A pleated wrapper end. `side` is -1 for the left one, which is the same part mirrored.
fn sweet_end(s: vec4<f32>, x: f32, mint: bool, side: f32, turn: vec2<f32>, glint: f32) -> vec4<f32> {
    if s.a < 0.004 {
        return vec4<f32>(0.0);
    }
    let across = (s.rg / s.a - 0.5) * 2.0;
    let n = vec3<f32>(across.x * side, across.y, sqrt(max(1.0 - dot(across, across), 0.0)));
    let shade = 0.42 + 0.58 * ramp(0.0, 0.42, (x - 60.0) / 76.0);
    return vec4<f32>(to_display(foil(turned(n, turn), colour_of(mint), 0.85, glint) * shade) * s.a, s.a);
}

// One of the sweets' parts, averaged over four points of the pixel: reflections change too
// quickly over the pleats for one. `at` is the pixel on the stage.
fn sweet_part(layer: Layer, at: vec2<f32>) -> vec4<f32> {
    let mint = layer.extra.w > 0.5;
    let turn = layer.extra.yz;
    var sum = vec4<f32>(0.0);
    for (var i = 0u; i < 4u; i++) {
        var o = vec2<f32>(0.125, 0.375);
        if (i & 1u) == 1u { o = vec2<f32>(-o.y, o.x); }
        if (i & 2u) == 2u { o = -o; }
        let p = at + o / splash.screen.z;
        let own = layer.m.xy * p.x + layer.m.zw * p.y + layer.t.xy;
        let uv = (own - layer.rect.xy) / layer.rect.zw;
        if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) {
            continue;
        }
        // Half the pixel's width is enough for each point.
        let level = max(layer.extra.x - 1.0, 0.0);
        let s = textureSampleLevel(atlas, atlas_sampler, layer.uv.xy + uv * layer.uv.zw, level);
        let bar = (dot(p, vec2<f32>(0.8, 0.6)) - splash.fade.z) / 17.0;
        let glint = splash.fade.w * (exp(-bar * bar) + 0.16 * exp(-bar * bar / 9.0));
        if layer.t.w == 2.0 {
            sum += sweet_body(s, own, mint, turn, glint);
        } else {
            sum += sweet_end(s, own.x, mint, 7.0 - 2.0 * layer.t.w, turn, glint);
        }
    }
    return sum * 0.25;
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

    // How much of what is behind is sofa or sweets: shadows fall only there.
    var solid = 0.0;
    let count = u32(splash.screen.w);
    for (var i = 0u; i < count; i++) {
        let layer = splash.layers[i];
        var q = layer.m.xy * p.x + layer.m.zw * p.y + layer.t.xy;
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
        var s: vec4<f32>;
        if layer.t.w >= 2.0 && layer.t.w <= 4.0 {
            s = sweet_part(layer, p);
        } else {
            s = textureSampleLevel(atlas, atlas_sampler, layer.uv.xy + at * layer.uv.zw, layer.extra.x);
        }
        if layer.t.w == 5.0 {
            s = vec4<f32>(vec3<f32>(0.584, 0.349, 0.204) * s.a, s.a) * solid;
        }
        s = s * layer.t.z;
        c = s.rgb + c * (1.0 - s.a);
        solid = s.a + solid * (1.0 - s.a);
    }

    // A touch of noise hides steps in the dark gradient; none in pure black.
    let noise = fract(52.9829189 * fract(dot(position.xy, vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
    c = max(c * splash.fade.x + noise / 255.0 * min(splash.fade.x * 4.0, 1.0), vec3<f32>(0.0));
    return vec4<f32>(srgb_to_linear(c), splash.fade.y);
}
