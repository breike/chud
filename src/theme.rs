//! Color palettes: bg / main / sub / subAlt / text.
//!
//! Reference for the initial palette set was the monkeytype theme collection; the
//! palettes here are self-contained values (no external dependency or naming tie-in).

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub name: &'static str,
    pub bg: u32,
    pub main: u32,
    pub sub: u32,
    pub sub_alt: u32,
    pub text: u32,
}

macro_rules! theme {
    ($name:expr, $bg:expr, $main:expr, $sub:expr, $suba:expr, $text:expr) => {
        Theme {
            name: $name,
            bg: $bg,
            main: $main,
            sub: $sub,
            sub_alt: $suba,
            text: $text,
        }
    };
}

pub const THEMES: &[Theme] = &[
    theme!(
        "serika dark",
        0x323437,
        0xe2b714,
        0x646669,
        0x2c2e31,
        0xd1d0c5
    ),
    theme!(
        "serika light",
        0xe1e1e3,
        0xe2b714,
        0xaaaeb3,
        0xd1d3d8,
        0x323437
    ),
    theme!("dracula", 0x282a36, 0xbd93f9, 0x6272a4, 0x44475a, 0xf8f8f2),
    theme!("nord", 0x2e3440, 0x88c0d0, 0x4c566a, 0x3b4252, 0xd8dee9),
    theme!(
        "nord light",
        0xeceff4,
        0x5e81ac,
        0x8f9bb0,
        0xd8dee9,
        0x2e3440
    ),
    theme!("gruvbox", 0x282828, 0xd79921, 0x665c54, 0x3c3836, 0xebdbb2),
    theme!(
        "catppuccin",
        0x1e1e2e,
        0xb4befe,
        0x6c7086,
        0x313244,
        0xcdd6f4
    ),
    theme!(
        "tokyo night",
        0x1a1b26,
        0x7aa2f7,
        0x444b6a,
        0x323650,
        0xc0caf5
    ),
    theme!("monokai", 0x2e2e2e, 0xa6e22e, 0x797979, 0x464646, 0xf8f8f2),
    theme!(
        "solarized dark",
        0x002b36,
        0x268bd2,
        0x586e75,
        0x073642,
        0x93a1a1
    ),
    theme!(
        "solarized light",
        0xfdf6e3,
        0x268bd2,
        0x93a1a1,
        0xeee8d5,
        0x586e75
    ),
    theme!("materia", 0x263238, 0x80cbc4, 0x546e7a, 0x37474f, 0xeeffff),
    theme!("olivia", 0x1c1d21, 0xe8a2af, 0x5b5b64, 0x292a2f, 0xf4eff4),
    theme!("lavender", 0x21222c, 0xb4befe, 0x6c7086, 0x2e2f3a, 0xdde1ee),
    theme!("mint", 0x0d1f22, 0x7ec6a7, 0x4d6b62, 0x16302f, 0xd7e8e1),
    theme!(
        "botanical",
        0x1a2721,
        0x9ccf9c,
        0x54705c,
        0x22352b,
        0xe2efe2
    ),
    theme!("camping", 0x1d1d1d, 0xe0a458, 0x6b6b6b, 0x2b2b2b, 0xdedede),
    theme!("copper", 0x17130f, 0xc98b5e, 0x6e5b4a, 0x241d17, 0xe8ddcf),
    theme!(
        "rose pine",
        0x191724,
        0xebbcba,
        0x6e6a86,
        0x1f1d2e,
        0xe0def4
    ),
    theme!("flexoki", 0x100f0f, 0x879a39, 0x575653, 0x1c1b1a, 0xcecdc3),
    theme!(
        "80s after dark",
        0x1b1d36,
        0xfca311,
        0x5b5e79,
        0x282a44,
        0xf2f2f2
    ),
    theme!("aurora", 0x1b2230, 0x7fd1c1, 0x50607a, 0x243044, 0xe6edf6),
    theme!("bento", 0x1b1d1f, 0xd4a373, 0x5f666b, 0x262a2d, 0xe9e9e9),
    theme!("carbon", 0x313131, 0xf85e84, 0x616161, 0x3d3d3d, 0xf5f5f5),
    theme!("discord", 0x2c2f33, 0x99aab5, 0x6b7280, 0x23272a, 0xffffff),
    theme!("frozen", 0x193549, 0x4fc1ff, 0x4a6b82, 0x22394d, 0xf0f8ff),
    theme!("github", 0x0d1117, 0x58a6ff, 0x6e7681, 0x161b22, 0xc9d1d9),
    theme!(
        "hackerman",
        0x0b0f0b,
        0x00ff41,
        0x1f7a2b,
        0x11210f,
        0xb6ffb6
    ),
    theme!(
        "magic girl",
        0x1b1226,
        0xff77c8,
        0x6b4a7a,
        0x281a36,
        0xf2dcff
    ),
    theme!(
        "metropolis",
        0x1a1a24,
        0xd4b1f0,
        0x5a5a72,
        0x242432,
        0xe8e8f0
    ),
    theme!("midnight", 0x0f1118, 0x6c8cff, 0x4a5170, 0x171a25, 0xdfe3f0),
    theme!(
        "modern dolch",
        0x25262c,
        0x8cd0c8,
        0x5b5d68,
        0x2e3037,
        0xe3e4e8
    ),
    theme!(
        "moonlight",
        0x1e2030,
        0x82aaff,
        0x545c7e,
        0x2a2d42,
        0xd6deeb
    ),
    theme!("mr sleek", 0x18181b, 0x60a5fa, 0x52525b, 0x232326, 0xe4e4e7),
    theme!(
        "night runner",
        0x101317,
        0x6fe3c4,
        0x43505c,
        0x181e24,
        0xdbe4ea
    ),
    theme!("one dark", 0x282c34, 0x61afef, 0x5c6370, 0x2c323c, 0xabb2bf),
    theme!(
        "pale nimbus",
        0xf3f2ef,
        0x6f91a8,
        0xa6a29b,
        0xe4e2dd,
        0x33322f
    ),
    theme!("retro", 0xdad3c1, 0x9c6b3f, 0x9a947f, 0xcdc6b3, 0x3b3a36),
    theme!("rudy", 0x1a191a, 0xe91e63, 0x5c4a52, 0x252325, 0xefefef),
    theme!("snes", 0x2b2b3b, 0xf2b134, 0x6a6a8c, 0x363649, 0xf0e6d2),
    theme!(
        "strawberry",
        0x1f1418,
        0xff6b8a,
        0x6b4650,
        0x291b20,
        0xffe3e9
    ),
    theme!("subwood", 0x1a1b1e, 0xa8b56a, 0x5a5e63, 0x24262a, 0xdfe1e3),
    theme!("sunset", 0x1e1a2b, 0xff9e64, 0x635a7a, 0x2a2438, 0xf3e9f7),
    theme!(
        "tangerine",
        0x1c150f,
        0xff9f1c,
        0x6f5a45,
        0x261c14,
        0xf7ead9
    ),
    theme!("terra", 0x181b1a, 0x74a57f, 0x4f5f58, 0x202624, 0xdfe7e2),
    theme!("trackday", 0x161616, 0xe1c07d, 0x5c5c5c, 0x222222, 0xe8e8e8),
    theme!("vscode", 0x1e1e1e, 0x007acc, 0x6f6f6f, 0x323233, 0xd4d4d4),
    theme!(
        "witch girl",
        0x201720,
        0xa68cd6,
        0x6a566e,
        0x2a1f2a,
        0xecdfef
    ),
    theme!("zenburn", 0x3f3f3f, 0xf0dfaf, 0x7f9f7f, 0x4f4f4f, 0xdcdccc),
];

pub fn index_of(name: &str) -> usize {
    THEMES
        .iter()
        .position(|t| t.name.eq_ignore_ascii_case(name))
        .unwrap_or(0)
}

pub fn rgb(c: u32) -> (u8, u8, u8) {
    (
        ((c >> 16) & 0xff) as u8,
        ((c >> 8) & 0xff) as u8,
        (c & 0xff) as u8,
    )
}

/// WCAG relative luminance of an sRGB color.
pub fn luminance(c: u32) -> f32 {
    let (r, g, b) = rgb(c);
    let f = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
}

/// WCAG contrast ratio between two colors (1.0 .. 21.0).
pub fn contrast(a: u32, b: u32) -> f32 {
    let (l1, l2) = (luminance(a), luminance(b));
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn lerp_color(a: u32, b: u32, t: f32) -> u32 {
    let (ar, ag, ab) = rgb(a);
    let (br, bg, bb) = rgb(b);
    let m = |x: u8, y: u8| -> u32 {
        ((x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0)) as u32
    };
    (m(ar, br) << 16) | (m(ag, bg) << 8) | m(ab, bb)
}

/// Push `fg` toward white or black (whichever gives more contrast) until it reaches
/// `min_ratio` against `bg`. Colors that already pass are returned unchanged.
pub fn ensure_contrast(fg: u32, bg: u32, min_ratio: f32) -> u32 {
    if contrast(fg, bg) >= min_ratio {
        return fg;
    }
    let target = if luminance(bg) < 0.5 {
        0xffffff
    } else {
        0x000000
    };
    // if even the extreme does not reach the target, return the extreme
    if contrast(target, bg) < min_ratio {
        return target;
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if contrast(lerp_color(fg, target, mid), bg) >= min_ratio {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    lerp_color(fg, target, hi)
}

impl Theme {
    /// A copy with foreground colors (`text`, `main`, `sub`) guaranteed readable on `bg`:
    /// body text >= 7:1, secondary text >= 5:1, accents/labels >= 4.5:1 (WCAG AA/AAA).
    /// Background colors (`bg`, `sub_alt`) stay exactly as in the palette.
    pub fn resolved(&self) -> Theme {
        Theme {
            name: self.name,
            bg: self.bg,
            main: ensure_contrast(self.main, self.bg, 5.0),
            sub: ensure_contrast(self.sub, self.bg, 5.5),
            sub_alt: self.sub_alt,
            text: ensure_contrast(self.text, self.bg, 8.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolved_themes_are_readable() {
        for t in THEMES {
            let r = t.resolved();
            assert!(
                contrast(r.text, r.bg) >= 8.0,
                "{}: text contrast {:.2}",
                t.name,
                contrast(r.text, r.bg)
            );
            assert!(
                contrast(r.sub, r.bg) >= 5.5,
                "{}: sub contrast {:.2}",
                t.name,
                contrast(r.sub, r.bg)
            );
            assert!(
                contrast(r.main, r.bg) >= 5.0,
                "{}: main contrast {:.2}",
                t.name,
                contrast(r.main, r.bg)
            );
            // background colors untouched
            assert_eq!(r.bg, t.bg);
            assert_eq!(r.sub_alt, t.sub_alt);
        }
    }

    #[test]
    fn contrast_basics() {
        assert!((contrast(0xffffff, 0x000000) - 21.0).abs() < 0.01);
        assert!((contrast(0x000000, 0x000000) - 1.0).abs() < 0.01);
        let fixed = ensure_contrast(0x646669, 0x323437, 5.5);
        assert!(contrast(fixed, 0x323437) >= 5.5);
        // already good colors are not modified
        assert_eq!(ensure_contrast(0xffffff, 0x000000, 4.5), 0xffffff);
    }
}
