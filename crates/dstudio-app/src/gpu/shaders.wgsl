// Timeline shaders: instanced (rounded) rects and per-pixel-column waveforms.
// All instance coordinates are physical pixels of the target texture.

struct Globals {
    target_size: vec2<f32>,
    light: f32,     // 1 = light theme (spec 034), 0 = dark
    _pad: f32,
};

@group(0) @binding(0) var<uniform> g: Globals;
// Packed min/max peak pyramids for every loaded asset (Rg32Float, 4096 wide).
@group(0) @binding(1) var peaks: texture_2d<f32>;

const PEAK_TEX_WIDTH: u32 = 4096u;

fn quad_corner(vi: u32) -> vec2<f32> {
    var c = array<vec2<f32>, 6>(
        vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0),
        vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0));
    return c[vi];
}

fn to_clip(p: vec2<f32>) -> vec4<f32> {
    let ndc = p / g.target_size * vec2(2.0, -2.0) + vec2(-1.0, 1.0);
    return vec4(ndc, 0.0, 1.0);
}

// ---------------------------------------------------------------- theme
// A dark-theme colour as the current theme shows it: the same mapping as `Tokens.ink()` in
// ui/tokens.slint and `theme::ink` in src/theme.rs (spec 034). Neutral colours (OKLCH chroma under
// 0.015) and dark tints have their lightness turned over; bright colourful ones and translucent
// dark ones stay.
fn srgb_to_lin(v: vec3<f32>) -> vec3<f32> {
    return select(pow((v + 0.055) / 1.055, vec3(2.4)), v / 12.92, v <= vec3(0.04045));
}
fn lin_to_srgb(v: vec3<f32>) -> vec3<f32> {
    let c = clamp(v, vec3(0.0), vec3(1.0));
    return select(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3(0.0031308));
}
fn ink(c: vec4<f32>) -> vec4<f32> {
    if (g.light < 0.5) { return c; }
    let lin = srgb_to_lin(c.rgb);
    let lms = pow(max(vec3(
        0.4122214708 * lin.r + 0.5363325363 * lin.g + 0.0514459929 * lin.b,
        0.2119034982 * lin.r + 0.6806995451 * lin.g + 0.1073969566 * lin.b,
        0.0883024619 * lin.r + 0.2817188376 * lin.g + 0.6299787005 * lin.b), vec3(0.0)), vec3(1.0 / 3.0));
    let L = 0.2104542553 * lms.x + 0.7936177850 * lms.y - 0.0040720468 * lms.z;
    let A = 1.9779984951 * lms.x - 2.4285922050 * lms.y + 0.4505937099 * lms.z;
    let B = 0.0259040371 * lms.x + 0.7827717662 * lms.y - 0.8086757660 * lms.z;
    if ((length(vec2(A, B)) >= 0.015 && L >= 0.4) || (c.a < 0.9 && L < 0.12)) { return c; }
    let L2 = clamp(0.97 - (L - 0.17), 0.0, 1.0);
    let l = L2 + 0.3963377774 * A + 0.2158037573 * B;
    let m = L2 - 0.1055613458 * A - 0.0638541728 * B;
    let s = L2 - 0.0894841775 * A - 1.2914855480 * B;
    let l3 = l * l * l;
    let m3 = m * m * m;
    let s3 = s * s * s;
    let rgb = vec3(
        4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3,
        -1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3,
        -0.0041960863 * l3 - 0.5118636345 * m3 + 1.5130102692 * s3);
    return vec4(lin_to_srgb(rgb), c.a);
}

// ---------------------------------------------------------------- rects
struct RectIn {
    @location(0) rect: vec4<f32>,   // x, y, w, h
    @location(1) color: vec4<f32>,  // straight alpha
    @location(2) params: vec4<f32>, // x: corner radius (px), w: 1 = same colour in both themes
};
struct RectOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) local: vec2<f32>,
    @location(2) @interpolate(flat) size: vec2<f32>,
    @location(3) @interpolate(flat) radius: f32,
};

@vertex
fn vs_rect(@builtin(vertex_index) vi: u32, inst: RectIn) -> RectOut {
    var o: RectOut;
    let c = quad_corner(vi);
    o.pos = to_clip(inst.rect.xy + c * inst.rect.zw);
    o.color = select(ink(inst.color), inst.color, inst.params.w > 0.5);
    o.local = c * inst.rect.zw;
    o.size = inst.rect.zw;
    o.radius = inst.params.x;
    return o;
}

@fragment
fn fs_rect(i: RectOut) -> @location(0) vec4<f32> {
    var a = i.color.a;
    if (i.radius > 0.0) {
        let half = i.size * 0.5;
        let q = abs(i.local - half) - (half - vec2(i.radius));
        let d = length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - i.radius;
        a = a * clamp(0.5 - d, 0.0, 1.0);
    }
    return vec4(i.color.rgb, a);
}

// ---------------------------------------------------------------- waveforms
struct WaveIn {
    @location(0) rect: vec4<f32>,   // waveform region, px
    @location(1) color: vec4<f32>,
    @location(2) params: vec4<f32>, // x: asset frame at rect.x, y: frames per px, z: last frame (exclusive)
    @location(3) src: vec4<u32>,    // x: base texel of the asset's pyramid, y: level-0 length, z: level count
    @location(4) fade_in: vec4<f32>, // x: its silent end, px, y: length, px (0 = none), z: curve
    @location(5) fade_out: vec4<f32>,
};
struct WaveOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) @interpolate(flat) rect: vec4<f32>,
    @location(2) @interpolate(flat) params: vec4<f32>,
    @location(3) @interpolate(flat) src: vec4<u32>,
    @location(4) @interpolate(flat) fade_in: vec4<f32>,
    @location(5) @interpolate(flat) fade_out: vec4<f32>,
};

@vertex
fn vs_wave(@builtin(vertex_index) vi: u32, inst: WaveIn) -> WaveOut {
    var o: WaveOut;
    o.pos = to_clip(inst.rect.xy + quad_corner(vi) * inst.rect.zw);
    o.color = ink(inst.color);
    o.rect = inst.rect;
    o.params = inst.params;
    o.src = inst.src;
    o.fade_in = inst.fade_in;
    o.fade_out = inst.fade_out;
    return o;
}

fn load_peak(index: u32) -> vec2<f32> {
    return textureLoad(peaks, vec2<i32>(i32(index % PEAK_TEX_WIDTH), i32(index / PEAK_TEX_WIDTH)), 0).xy;
}

// The gain `d` px from the silent end of a fade (dstudio_core::model::fade_gain).
fn fade_gain(d: f32, fade: vec4<f32>) -> f32 {
    if (fade.y <= 0.0 || d >= fade.y) { return 1.0; }
    if (d <= 0.0) { return 0.0; }
    let power = 1.0 + 1.7 * abs(fade.z);
    return 1.0 / (1.0 + (2.0 + fade.z) / (2.0 - fade.z) * pow((fade.y - d) / d, power));
}

@fragment
fn fs_wave(i: WaveOut) -> @location(0) vec4<f32> {
    let col = floor(i.pos.x) - i.rect.x;
    let fpp = max(i.params.y, 1.0);
    let s0 = max(i.params.x + col * fpp, 0.0);
    let s1 = min(s0 + fpp, i.params.z);
    if (s0 >= i.params.z) { discard; }
    // Level 0 holds one min/max pair per 32 frames; level l per 32 << l frames.
    let lvl = u32(clamp(floor(log2(fpp / 32.0)), 0.0, f32(i.src.z - 1u)));
    var off = 0u;
    var len = i.src.y;
    for (var l = 0u; l < lvl; l++) {
        off += len;
        len = (len + 1u) / 2u;
    }
    let shift = 5u + lvl;
    let a = u32(s0) >> shift;
    if (a >= len) { discard; }
    let b = min(min(u32(max(s1 - 1.0, s0)) >> shift, len - 1u), a + 3u);
    let base = i.src.x + off;
    var mn = 1.0;
    var mx = -1.0;
    for (var k = a; k <= b; k++) {
        let p = load_peak(base + k);
        mn = min(mn, p.x);
        mx = max(mx, p.y);
    }
    let mid = i.rect.y + i.rect.w * 0.5;
    let gain = fade_gain(i.pos.x - i.fade_in.x, i.fade_in) * fade_gain(i.fade_out.x - i.pos.x, i.fade_out);
    let half = i.rect.w * 0.5 * 0.92 * gain;
    let top = mid - clamp(mx, -1.0, 1.0) * half - 0.5;
    let bot = mid - clamp(mn, -1.0, 1.0) * half + 0.5;
    let y = i.pos.y;
    let cov = clamp(min(y - top, bot - y) + 0.5, 0.0, 1.0);
    if (cov <= 0.0) { discard; }
    return vec4(i.color.rgb, i.color.a * cov);
}
