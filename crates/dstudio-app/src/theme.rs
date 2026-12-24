//! Light and dark theme (spec 034).
//!
//! Every colour in the app is written for the dark theme. The light theme is one mapping applied
//! where colours are drawn, so the two themes can never drift apart:
//!
//! - Slint: `Tokens.ink()` in `ui/tokens.slint`, around every colour literal and every colour
//!   that comes from Rust (device panel paths, texts, tiles).
//! - wgpu (timeline and piano roll): `ink` in `gpu/shaders.wgsl`, per vertex, switched by
//!   [`crate::gpu::Renderer::set_light`]; the pass's clear colour goes through [`ink_rgb`].
//!
//! The mapping: a neutral colour (OKLCH chroma under [`NEUTRAL_CHROMA`]) or a dark tint (lightness
//! under [`TINT_LIGHTNESS`]) has its lightness turned over, so dark surfaces become light surfaces
//! and light text becomes dark text. Translucent near-black colours (shadows, scrims) and bright
//! colourful ones (track colours, the accent, meters, waveforms) keep their dark-theme values. [`ink`] is the reference the Slint and WGSL copies follow.

use crate::controller::Controller;
use crate::{AppWindow, Tokens};
use dstudio_core::ColorIndex;
use slint::{Color, ComponentHandle};

impl Controller {
    /// The light theme is on (Settings › General › Appearance, or `--theme` for this run).
    pub fn light_theme(&self) -> bool {
        self.settings.theme_override.unwrap_or(self.settings.prefs.general.light_theme)
    }

    /// A track's colour on a panel, and the accent of its device cards. Slint shows it as it
    /// comes, so the master's white turns dark here for the light theme.
    pub fn panel_color(&self, c: ColorIndex) -> Color {
        let color = crate::ui_helpers::card_color(c);
        if c == ColorIndex::MASTER && self.light_theme() { ink(color) } else { color }
    }

    /// Settings › General › Theme: Dark (false) or Light (true), saved at once. The timeline and
    /// piano roll pick it up on their next frame (main.rs passes it to `Renderer::set_light`).
    pub fn set_light_theme(&mut self, light: bool) {
        self.settings.theme_override = None;
        if self.settings.prefs.general.light_theme == light {
            self.ui_dirty = true;
            return;
        }
        self.settings.prefs.general.light_theme = light;
        self.save_prefs();
        self.ui_dirty = true;
    }

    /// Hand the theme to Slint (`Tokens.light`); setting an unchanged value redraws nothing.
    pub fn push_theme(&self, app: &AppWindow) {
        let t = app.global::<Tokens>();
        if t.get_light() != self.light_theme() {
            t.set_light(self.light_theme());
        }
    }
}

/// OKLCH chroma under which a colour counts as a neutral grey.
pub const NEUTRAL_CHROMA: f32 = 0.015;

/// The light theme's lightness for a dark-theme neutral of lightness `l` (OKLCH, 0..1). The
/// window background (L 0.17) lands at 0.97 and primary text (L 0.92) at 0.22.
pub fn flip_lightness(l: f32) -> f32 {
    (0.97 - (l - 0.17)).clamp(0.0, 1.0)
}

/// Under this OKLCH lightness a colourful colour is a dark tint (a clip body, a tinted
/// panel) and turns light like a neutral one.
pub const TINT_LIGHTNESS: f32 = 0.4;

/// Whether the light theme leaves a colour of this lightness, chroma and alpha as it is:
/// bright colourful ones, and translucent near-black ones (shadows and scrims, under 90 %
/// opaque). A translucent dark grey is a dimming veil (automation over the lanes) and turns
/// into a light veil.
fn keeps(l: f32, chroma: f32, alpha: f32) -> bool {
    (chroma >= NEUTRAL_CHROMA && l >= TINT_LIGHTNESS) || (alpha < 0.9 && l < 0.12)
}

/// `c` as the light theme shows it (the same as `Tokens.ink(c)` with `Tokens.light` on).
pub fn ink(c: Color) -> Color {
    let k = c.to_oklch();
    if keeps(k.lightness, k.chroma, k.alpha) {
        return c;
    }
    Color::from_oklch(flip_lightness(k.lightness), k.chroma, k.hue, k.alpha)
}

/// `c` used as text in the light theme (the same as `Tokens.text-ink(c)`): bright colourful text
/// is taken down to OKLCH lightness 0.5 so it reads on light surfaces; anything else as [`ink`].
#[cfg(test)]
fn text_ink(c: Color) -> Color {
    let k = c.to_oklch();
    if k.chroma < NEUTRAL_CHROMA || k.lightness <= 0.6 {
        return ink(c);
    }
    Color::from_oklch(0.5, k.chroma, k.hue, k.alpha)
}

/// An opaque sRGB colour (0..1 channels) as the light theme shows it, for the wgpu clear colour.
pub fn ink_rgb(rgb: [f64; 3]) -> [f64; 3] {
    let c = Color::from_rgb_f32(rgb[0] as f32, rgb[1] as f32, rgb[2] as f32);
    let o = ink(c);
    [o.red() as f64 / 255.0, o.green() as f64 / 255.0, o.blue() as f64 / 255.0]
}

/// Mirror of the WGSL `ink` (straight-alpha sRGB in 0..1), kept to check the shader's maths
/// against [`ink`] in tests. Works in f64 so the shader's constants can be copied as they are.
#[cfg(test)]
fn ink_srgb(c: [f32; 4]) -> [f32; 4] {
    fn to_lin(v: f64) -> f64 {
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    }
    fn to_srgb(v: f64) -> f32 {
        let v = v.clamp(0.0, 1.0);
        (if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) as f32
    }
    let (r, g, b) = (to_lin(c[0] as f64), to_lin(c[1] as f64), to_lin(c[2] as f64));
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let ll = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let aa = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let bb = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    if keeps(ll as f32, aa.hypot(bb) as f32, c[3]) {
        return c;
    }
    let ll = flip_lightness(ll as f32) as f64;
    let l = (ll + 0.3963377774 * aa + 0.2158037573 * bb).powi(3);
    let m = (ll - 0.1055613458 * aa - 0.0638541728 * bb).powi(3);
    let s = (ll - 0.0894841775 * aa - 1.2914855480 * bb).powi(3);
    let r = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
    let g = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
    let b = -0.0041960863 * l - 0.5118636345 * m + 1.5130102692 * s;
    [to_srgb(r), to_srgb(g), to_srgb(b), c[3]]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An opaque `RRGGBB` colour.
    fn hex(v: u32) -> Color {
        Color::from_argb_encoded(0xff00_0000 | v)
    }

    /// `RRGGBB` at `alpha` (0..255).
    fn hexa(v: u32, alpha: u8) -> Color {
        Color::from_argb_encoded((alpha as u32) << 24 | v)
    }

    fn luma(c: Color) -> f32 {
        c.to_oklch().lightness
    }

    #[test]
    fn surfaces_turn_light_and_text_turns_dark() {
        // Window, panel and control backgrounds become light; primary and secondary text dark.
        for bg in [0x101114, 0x1a1b1e, 0x292a2f] {
            assert!(luma(ink(hex(bg))) > 0.8, "{bg:06x} -> {:?}", ink(hex(bg)));
        }
        for text in [0xe5e5e8, 0xffffff, 0x9d9d9f] {
            assert!(luma(ink(hex(text))) < 0.55, "{text:06x} -> {:?}", ink(hex(text)));
        }
        // Text keeps enough contrast with the window (OKLCH lightness gap).
        assert!(luma(ink(hex(0x101114))) - luma(ink(hex(0xe5e5e8))) > 0.6);
    }

    #[test]
    fn colourful_and_shadow_colours_stay() {
        // Accent, a track colour, the meter green and a translucent black shadow.
        for c in [hex(0x2752f5), hex(0xec5c9f), hex(0x4fc57b), hexa(0x000000, 0x4d)] {
            assert_eq!(ink(c), c);
        }
        // The automation veil (a translucent dark grey) turns into a light veil.
        let veil = ink(hexa(0x18191a, 0xab));
        assert!(luma(veil) > 0.8 && veil.alpha() == 0xab);
        // A pale clip body tinted with its track colour stays pale.
        assert_eq!(ink(hex(0xf9e8db)), hex(0xf9e8db));
        // A translucent white overlay (hover tint) becomes a translucent dark one.
        let o = ink(hexa(0xffffff, 0x14));
        assert_eq!(o.alpha(), 0x14);
        assert!(luma(o) < 0.3);
    }

    #[test]
    fn bright_text_reads_on_light_surfaces() {
        // A card's value tint (OKLCH L 0.87) and the automation gold become mid-tone text.
        for c in [hex(0xf9c9a8), hex(0xebc542)] {
            let t = text_ink(c);
            assert!((luma(t) - 0.5).abs() < 0.02, "{c:?} -> {t:?}");
            assert!(luma(ink(hex(0x1a1b1e))) - luma(t) > 0.35);
        }
        // Grey text follows ink().
        assert_eq!(text_ink(hex(0xe5e5e8)), ink(hex(0xe5e5e8)));
    }

    #[test]
    fn shader_maths_match_slint() {
        let colours = [hex(0x101114), hex(0x1a1b1e), hex(0x2c2d30), hex(0x767678), hex(0xe5e5e8), hex(0xffffff)];
        let more = [hex(0x2752f5), hex(0xf9e8db), hex(0x3a2a1a), hexa(0xffffff, 0x40), hexa(0x222328, 0xf2)];
        for c in colours.into_iter().chain(more) {
            let f = c.to_argb_f32();
            let o = ink_srgb([f.red, f.green, f.blue, f.alpha]);
            let want = ink(c).to_argb_f32();
            for (got, want) in [(o[0], want.red), (o[1], want.green), (o[2], want.blue), (o[3], want.alpha)] {
                assert!((got - want).abs() < 3.0 / 255.0, "{c:?}: {o:?} vs {want:?}");
            }
        }
    }
}
