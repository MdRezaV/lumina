//! The Lumina design tokens, ported from the Tailwind theme in src/index.css.
//!
//! Every colour in the interface comes from here: the product is a network
//! instrument, a warm graphite panel with a single azure accent, so the
//! palette is kept as one table instead of being scattered over the views.

use gpui::Rgba;

/// A colour written as a hex value, fully opaque.
pub const fn hex(value: u32) -> Rgba {
    Rgba {
        r: ((value >> 16) & 0xff) as f32 / 255.0,
        g: ((value >> 8) & 0xff) as f32 / 255.0,
        b: (value & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

/// A colour written as a hex value with an alpha channel, the way the CSS
/// tokens express their translucent surfaces.
pub const fn hexa(value: u32, a: f32) -> Rgba {
    Rgba {
        r: ((value >> 16) & 0xff) as f32 / 255.0,
        g: ((value >> 8) & 0xff) as f32 / 255.0,
        b: (value & 0xff) as f32 / 255.0,
        a,
    }
}

/// The four themes of the product.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeKind {
    /// Follow the desktop preference.
    System,
    Dark,
    Light,
    Black,
}

impl ThemeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeKind::System => "system",
            ThemeKind::Dark => "dark",
            ThemeKind::Light => "light",
            ThemeKind::Black => "black",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(value: &str) -> Self {
        match value {
            "dark" => ThemeKind::Dark,
            "light" => ThemeKind::Light,
            "black" => ThemeKind::Black,
            _ => ThemeKind::System,
        }
    }

    pub const ALL: [ThemeKind; 4] = [
        ThemeKind::System,
        ThemeKind::Dark,
        ThemeKind::Light,
        ThemeKind::Black,
    ];
}

/// The radius of a control: 0.625rem, as the CSS token says.
pub const RADIUS: f32 = 10.0;
pub const RADIUS_SM: f32 = RADIUS * 0.6;
pub const RADIUS_MD: f32 = RADIUS * 0.8;
pub const RADIUS_LG: f32 = RADIUS;
pub const RADIUS_XL: f32 = RADIUS * 1.4;
pub const RADIUS_2XL: f32 = RADIUS * 1.8;

/// The sans face of the interface.
pub const FONT_SANS: &str = "Inter";
/// The mono face, used for numbers and addresses.
pub const FONT_MONO: &str = "JetBrains Mono";

/// The whole palette of one theme.
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub kind: ThemeKind,

    pub background: Rgba,
    pub foreground: Rgba,
    pub card: Rgba,
    pub card_foreground: Rgba,
    pub popover: Rgba,
    pub popover_foreground: Rgba,
    pub primary: Rgba,
    pub primary_foreground: Rgba,
    pub primary_strong: Rgba,
    pub primary_soft: Rgba,
    pub primary_soft_foreground: Rgba,
    pub secondary: Rgba,
    pub secondary_foreground: Rgba,
    pub muted: Rgba,
    pub muted_foreground: Rgba,
    pub accent: Rgba,
    pub accent_foreground: Rgba,
    pub destructive: Rgba,
    pub destructive_foreground: Rgba,
    pub border: Rgba,
    pub input: Rgba,
    pub ring: Rgba,

    pub chart_1: Rgba,
    pub chart_2: Rgba,
    pub chart_3: Rgba,
    pub chart_4: Rgba,
    pub chart_5: Rgba,

    pub sidebar: Rgba,
    pub sidebar_foreground: Rgba,
    pub sidebar_primary: Rgba,
    pub sidebar_primary_foreground: Rgba,
    pub sidebar_accent: Rgba,
    pub sidebar_accent_foreground: Rgba,
    pub sidebar_border: Rgba,
    pub sidebar_ring: Rgba,

    pub canvas: Rgba,
    pub panel: Rgba,
    pub rail: Rgba,
    pub rail_foreground: Rgba,
    pub hairline: Rgba,
    pub hairline_strong: Rgba,
    pub elevated: Rgba,
    pub overlay: Rgba,
    pub field: Rgba,

    pub success: Rgba,
    pub success_soft: Rgba,
    pub warning: Rgba,
    pub warning_soft: Rgba,
    pub danger: Rgba,
    pub danger_soft: Rgba,
    pub idle: Rgba,
}

impl Theme {
    pub fn light() -> Theme {
        Theme {
            kind: ThemeKind::Light,
            background: hex(0xf4f4f3),
            foreground: hex(0x1a1918),
            card: hex(0xffffff),
            card_foreground: hex(0x1a1918),
            popover: hex(0xffffff),
            popover_foreground: hex(0x1a1918),
            primary: hex(0x1e4bb8),
            primary_foreground: hex(0xffffff),
            primary_strong: hex(0x1e4bb8),
            primary_soft: hexa(0x1e4bb8, 0.12),
            primary_soft_foreground: hex(0x1a44ac),
            secondary: hex(0xe9e9e7),
            secondary_foreground: hex(0x1a1918),
            muted: hex(0xeeeef0),
            muted_foreground: hex(0x5f5d5a),
            accent: hex(0xe6e6e4),
            accent_foreground: hex(0x1a1918),
            destructive: hex(0xb32d33),
            destructive_foreground: hex(0xffffff),
            border: hexa(0x181715, 0.11),
            input: hexa(0x181715, 0.16),
            ring: hex(0x1e4bb8),

            chart_1: hex(0x1e4bb8),
            chart_2: hex(0x2f9e6e),
            chart_3: hex(0xc4841d),
            chart_4: hex(0xcf3b41),
            chart_5: hex(0x6d6960),

            sidebar: hex(0xebebe9),
            sidebar_foreground: hex(0x1a1918),
            sidebar_primary: hex(0x1e4bb8),
            sidebar_primary_foreground: hex(0xffffff),
            sidebar_accent: hex(0xe0e0de),
            sidebar_accent_foreground: hex(0x1a1918),
            sidebar_border: hexa(0x181715, 0.10),
            sidebar_ring: hex(0x1e4bb8),

            canvas: hex(0xf4f4f3),
            panel: hex(0xffffff),
            rail: hex(0xebebe9),
            rail_foreground: hex(0x1a1918),
            hairline: hexa(0x181715, 0.11),
            hairline_strong: hexa(0x181715, 0.20),
            elevated: hex(0xffffff),
            overlay: hexa(0x1c1a16, 0.42),
            field: hexa(0x181715, 0.035),

            success: hex(0x116a3d),
            success_soft: hexa(0x116a3d, 0.10),
            warning: hex(0x8f4f07),
            warning_soft: hexa(0x8f4f07, 0.10),
            danger: hex(0xb32d33),
            danger_soft: hexa(0xb32d33, 0.10),
            idle: hex(0x6f6a61),
        }
    }

    pub fn dark() -> Theme {
        Theme {
            kind: ThemeKind::Dark,
            background: hex(0x131211),
            foreground: hex(0xefede8),
            card: hex(0x1b1a18),
            card_foreground: hex(0xefede8),
            popover: hex(0x201f1d),
            popover_foreground: hex(0xefede8),
            primary: hex(0x2563eb),
            primary_foreground: hex(0xffffff),
            primary_strong: hex(0x60a5fa),
            primary_soft: hexa(0x60a5fa, 0.16),
            primary_soft_foreground: hex(0xa9cdff),
            secondary: hex(0x262421),
            secondary_foreground: hex(0xefede8),
            muted: hex(0x221f1d),
            muted_foreground: hex(0x9c978e),
            accent: hex(0x2c2926),
            accent_foreground: hex(0xf6f3ee),
            destructive: hex(0xf2555a),
            destructive_foreground: hex(0xffffff),
            border: hexa(0xefede8, 0.09),
            input: hexa(0xefede8, 0.13),
            ring: hex(0x7cb3ff),

            chart_1: hex(0x60a5fa),
            chart_2: hex(0x3fcf8e),
            chart_3: hex(0xe8a33d),
            chart_4: hex(0xf2555a),
            chart_5: hex(0x9c978e),

            sidebar: hex(0x0e0d0c),
            sidebar_foreground: hex(0xefede8),
            sidebar_primary: hex(0x2563eb),
            sidebar_primary_foreground: hex(0xffffff),
            sidebar_accent: hex(0x262421),
            sidebar_accent_foreground: hex(0xf6f3ee),
            sidebar_border: hexa(0xefede8, 0.07),
            sidebar_ring: hex(0x7cb3ff),

            canvas: hex(0x131211),
            panel: hex(0x1b1a18),
            rail: hex(0x0e0d0c),
            rail_foreground: hex(0xefede8),
            hairline: hexa(0xefede8, 0.09),
            hairline_strong: hexa(0xefede8, 0.19),
            elevated: hex(0x201f1d),
            overlay: hexa(0x080807, 0.68),
            field: hexa(0xefede8, 0.045),

            success: hex(0x3fcf8e),
            success_soft: hexa(0x3fcf8e, 0.12),
            warning: hex(0xe8a33d),
            warning_soft: hexa(0xe8a33d, 0.12),
            danger: hex(0xf2555a),
            danger_soft: hexa(0xf2555a, 0.12),
            idle: hex(0x6f6b65),
        }
    }

    pub fn black() -> Theme {
        Theme {
            kind: ThemeKind::Black,
            background: hex(0x000000),
            foreground: hex(0xf2f0eb),
            card: hex(0x0d0d0c),
            card_foreground: hex(0xf2f0eb),
            popover: hex(0x131312),
            popover_foreground: hex(0xf2f0eb),
            primary: hex(0x2563eb),
            primary_foreground: hex(0xffffff),
            primary_strong: hex(0x60a5fa),
            primary_soft: hexa(0x60a5fa, 0.18),
            primary_soft_foreground: hex(0xa9cdff),
            secondary: hex(0x1e1d1b),
            secondary_foreground: hex(0xf2f0eb),
            muted: hex(0x171615),
            muted_foreground: hex(0x8e8981),
            accent: hex(0x232120),
            accent_foreground: hex(0xf7f4ef),
            destructive: hex(0xff5f63),
            destructive_foreground: hex(0xffffff),
            border: hexa(0xf2f0eb, 0.10),
            input: hexa(0xf2f0eb, 0.14),
            ring: hex(0x7cb3ff),

            chart_1: hex(0x60a5fa),
            chart_2: hex(0x3fcf8e),
            chart_3: hex(0xe8a33d),
            chart_4: hex(0xff5f63),
            chart_5: hex(0x8e8981),

            sidebar: hex(0x000000),
            sidebar_foreground: hex(0xf2f0eb),
            sidebar_primary: hex(0x2563eb),
            sidebar_primary_foreground: hex(0xffffff),
            sidebar_accent: hex(0x1e1d1b),
            sidebar_accent_foreground: hex(0xf7f4ef),
            sidebar_border: hexa(0xf2f0eb, 0.08),
            sidebar_ring: hex(0x7cb3ff),

            canvas: hex(0x000000),
            panel: hex(0x0d0d0c),
            rail: hex(0x000000),
            rail_foreground: hex(0xf2f0eb),
            hairline: hexa(0xf2f0eb, 0.10),
            hairline_strong: hexa(0xf2f0eb, 0.20),
            elevated: hex(0x131312),
            overlay: hexa(0x000000, 0.78),
            field: hexa(0xf2f0eb, 0.05),

            success: hex(0x3fcf8e),
            success_soft: hexa(0x3fcf8e, 0.12),
            warning: hex(0xe8a33d),
            warning_soft: hexa(0xe8a33d, 0.12),
            danger: hex(0xff5f63),
            danger_soft: hexa(0xff5f63, 0.12),
            idle: hex(0x6b6760),
        }
    }

    /// Resolves a theme request against the desktop preference, which is what
    /// the system theme does.
    pub fn resolve(kind: ThemeKind, system_prefers_dark: bool) -> Theme {
        match kind {
            ThemeKind::Light => Theme::light(),
            ThemeKind::Dark => Theme::dark(),
            ThemeKind::Black => Theme::black(),
            ThemeKind::System => {
                if system_prefers_dark {
                    Theme::dark()
                } else {
                    Theme::light()
                }
            }
        }
    }

    /// The colour of a connection status.
    pub fn status_color(&self, status: &str) -> Rgba {
        match status {
            "connected" => self.success,
            "connecting" | "reconnecting" => self.warning,
            "error" | "failed" => self.danger,
            _ => self.idle,
        }
    }
}
