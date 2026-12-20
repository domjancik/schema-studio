//! Shared color notation for Studio editors. The engine stores sRGB hex.
use std::sync::LazyLock;
use vello::peniko::color::{Srgb, parse_color};

const NAMES: &str = "
Alice Blue,Antique White,Cyan,Aqua,Aquamarine,Azure,Beige,Bisque,Black,Blanched Almond,
Blue,Blue Violet,Brown,Burlywood,Cadet Blue,Chartreuse,Chocolate,Coral,Cornflower Blue,
Cornsilk,Crimson,Dark Blue,Dark Cyan,Dark Goldenrod,Dark Gray,Dark Green,Dark Khaki,
Dark Magenta,Dark Olive Green,Dark Orange,Dark Orchid,Dark Red,Dark Salmon,Dark Sea Green,
Dark Slate Blue,Dark Slate Gray,Dark Turquoise,Dark Violet,Deep Pink,Deep Sky Blue,
Dim Gray,Dodger Blue,Firebrick,Floral White,Forest Green,Magenta,Fuchsia,Gainsboro,
Ghost White,Gold,Goldenrod,Gray,Green,Green Yellow,Honeydew,Hot Pink,Indian Red,Indigo,
Ivory,Khaki,Lavender,Lavender Blush,Lawn Green,Lemon Chiffon,Light Blue,Light Coral,
Light Cyan,Light Goldenrod Yellow,Light Gray,Light Green,Light Pink,Light Salmon,Light Sea Green,
Light Sky Blue,Light Slate Gray,Light Steel Blue,Light Yellow,Lime,Lime Green,Linen,
Maroon,Medium Aquamarine,Medium Blue,Medium Orchid,Medium Purple,Medium Sea Green,
Medium Slate Blue,Medium Spring Green,Medium Turquoise,Medium Violet Red,Midnight Blue,
Mint Cream,Misty Rose,Moccasin,Navajo White,Navy,Old Lace,Olive,Olive Drab,Orange,
Orange Red,Orchid,Pale Goldenrod,Pale Green,Pale Turquoise,Pale Violet Red,Papaya Whip,
Peach Puff,Peru,Pink,Plum,Powder Blue,Purple,Rebecca Purple,Red,Rosy Brown,Royal Blue,
Saddle Brown,Salmon,Sandy Brown,Sea Green,Seashell,Sienna,Silver,Sky Blue,Slate Blue,
Slate Gray,Snow,Spring Green,Steel Blue,Tan,Teal,Thistle,Tomato,Turquoise,Violet,
Wheat,White,White Smoke,Yellow,Yellow Green";

fn compact(s: &str) -> String {
    s.to_ascii_lowercase()
        .replace([' ', '-', '_'], "")
        .replace("grey", "gray")
}

static PALETTE: LazyLock<Vec<(&str, String, u32)>> = LazyLock::new(|| {
    let mut colors = vec![
        ("Amber", "amber".into(), 0xffbf00),
        ("Mint", "mint".into(), crate::MINT),
    ];
    for label in NAMES.split(',').map(str::trim) {
        let key = compact(label);
        if let Ok(c) = parse_color(&key) {
            let c = c.to_alpha_color::<Srgb>().to_rgba8();
            colors.push((label, key, u32::from_be_bytes([0, c.r, c.g, c.b])));
        }
    }
    colors
});

pub fn name(rgb: u32) -> Option<&'static str> {
    PALETTE.iter().find(|i| i.2 == rgb).map(|i| i.0)
}

pub fn suggest(text: &str) -> Option<(&'static str, u32)> {
    let prefix = compact(text.trim());
    if prefix.len() < 2 {
        return None;
    }
    PALETTE
        .iter()
        .filter(|(_, key, _)| key.starts_with(&prefix))
        .min_by_key(|(_, key, _)| key.len())
        .map(|(label, _, rgb)| (*label, *rgb))
}

pub fn hex(rgb: u32) -> String {
    format!("#{:06x}", rgb & 0xffffff)
}

fn pack(channels: [f64; 3]) -> u32 {
    let [r, g, b] = channels.map(|x| x.round() as u8);
    u32::from_be_bytes([0, r, g, b])
}

pub fn to_hsv(rgb: u32) -> [f64; 3] {
    let [_, r, g, b] = rgb.to_be_bytes().map(f64::from);
    let high = r.max(g).max(b);
    let delta = high - r.min(g).min(b);
    let value = high * 100. / 255.;
    if delta == 0. {
        return [0., 0., value];
    }
    let sector = if high == r {
        (g - b) / delta
    } else if high == g {
        2. + (b - r) / delta
    } else {
        4. + (r - g) / delta
    };
    [sector.rem_euclid(6.) * 60., delta * 100. / high, value]
}

pub fn from_hsv([h, s, v]: [f64; 3]) -> u32 {
    let h = h.rem_euclid(360.) / 60.;
    let high = 255. * v.clamp(0., 100.) / 100.;
    let span = high * s.clamp(0., 100.) / 100.;
    let low = high - span;
    let mid = low + span * (1. - (h % 2. - 1.).abs());
    pack(match h as u8 {
        0 => [high, mid, low],
        1 => [mid, high, low],
        2 => [low, high, mid],
        3 => [low, mid, high],
        4 => [mid, low, high],
        _ => [high, low, mid],
    })
}

fn triple(input: &str, hsv: bool) -> Result<[f64; 3], String> {
    let error = if hsv {
        "Use HSV(0–360°, 0–100%, 0–100%)"
    } else {
        "Use RGB(0–255, 0–255, 0–255)"
    };
    let input = input.trim();
    let body = if let Some(body) = input.strip_prefix('(') {
        body.strip_suffix(')').ok_or(error)?
    } else {
        input
    };
    let parts: Vec<_> = if body.contains(',') {
        body.split(',').map(str::trim).collect()
    } else {
        body.split_whitespace().collect()
    };
    if parts.len() != 3 {
        return Err(error.into());
    }
    let mut values = [0.; 3];
    for (i, part) in parts.into_iter().enumerate() {
        let hue = hsv && i == 0;
        let suffix = if hue {
            part.strip_suffix('°').or_else(|| part.strip_suffix("deg"))
        } else {
            part.strip_suffix('%')
        };
        let n: f64 = suffix.unwrap_or(part).trim().parse().map_err(|_| error)?;
        let max = if hue {
            360.
        } else if hsv || suffix.is_some() {
            100.
        } else {
            255.
        };
        if !(0.0..=max).contains(&n) {
            return Err(error.into());
        }
        values[i] = if hsv { n } else { n * 255. / max };
    }
    Ok(values)
}

/// Preserve the user's hue and saturation even when the RGB preview is gray or black.
pub fn typed_hsv(text: &str) -> Option<[f64; 3]> {
    let s = text.trim();
    if !s.get(..3)?.eq_ignore_ascii_case("hsv") {
        return None;
    }
    triple(&s[3..].to_ascii_lowercase(), true).ok()
}

fn decode(text: &str) -> Result<(u32, Option<u8>), String> {
    let s = text.trim().to_ascii_lowercase();
    let digits = s.strip_prefix('#').unwrap_or(&s);
    if matches!(digits.len(), 3 | 4 | 6 | 8) && digits.bytes().all(|v| v.is_ascii_hexdigit()) {
        let expanded;
        let digits = if digits.len() <= 4 {
            expanded = digits.chars().flat_map(|c| [c, c]).collect::<String>();
            &expanded[..]
        } else {
            digits
        };
        let value = u32::from_str_radix(digits, 16).map_err(|_| "Invalid hex digits")?;
        return Ok(if digits.len() == 8 {
            (value >> 8, Some(value as u8))
        } else {
            (value, None)
        });
    }
    if s.starts_with('#') {
        return Err("Use #RGB, #RRGGBB or include alpha".into());
    }
    if let Some(body) = s.strip_prefix("hsv") {
        return Ok((from_hsv(triple(body, true)?), None));
    }
    if let Some(body) = s.strip_prefix("rgb") {
        return Ok((pack(triple(body, false)?), None));
    }
    if s.contains(',') || s.starts_with(|c: char| c.is_ascii_digit()) {
        return Ok((pack(triple(&s, false)?), None));
    }
    let key = compact(&s);
    PALETTE
        .iter()
        .find(|v| v.1 == key)
        .map(|v| (v.2, None))
        .ok_or_else(|| "Try a color name, #hex, RGB or HSV".into())
}

pub fn parse(text: &str) -> Result<u32, String> {
    decode(text).map(|v| v.0)
}

/// Keep any existing opacity unless the user supplies a new alpha channel.
pub fn normalize(text: &str, original: &str) -> Result<String, String> {
    let (rgb, alpha) = decode(text)?;
    let mut out = hex(rgb);
    if let Some(a) = alpha.or_else(|| decode(original).ok()?.1) {
        out.push_str(&format!("{a:02x}"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_aliases() {
        assert_eq!(PALETTE.len(), NAMES.split(',').count() + 2);
        for (label, _, rgb) in PALETTE.iter() {
            assert_eq!(parse(label), Ok(*rgb));
            assert_eq!(parse(name(*rgb).unwrap()), Ok(*rgb));
        }
        assert_eq!(parse(" deep SKY-blue "), Ok(0x00bfff));
        assert_eq!(parse("grey"), Ok(0x808080));
        assert_eq!(parse("amber"), Ok(0xffbf00));
        assert_eq!(suggest("blU"), Some(("Blue", 0x0000ff)));
        assert_eq!(suggest("deep sky"), Some(("Deep Sky Blue", 0x00bfff)));
        assert_eq!(suggest(""), None);
    }

    #[test]
    fn notation_and_opacity() {
        for input in [
            "#0fF",
            "00FFFF",
            "cyan",
            "RGB(0, 255, 255)",
            "0 100% 100%",
            "HSV(180°,100%,100%)",
            "hsv 180 100 100",
        ] {
            assert_eq!(normalize(input, "#ffffff80").unwrap(), "#00ffff80");
        }
        assert_eq!(normalize("#abcd", "#12345678").unwrap(), "#aabbccdd");
        assert_eq!(normalize("abc12300", "").unwrap(), "#abc12300");
        assert_eq!(parse("hsv(360deg, 100, 50)"), Ok(0x800000));
        assert_eq!(parse("rgb(0.5, 20%, 50%)"), Ok(0x013380));
        for bad in [
            "",
            "#12",
            "rgb(1 2)",
            "rgb(3,,4)",
            "hsv(361 20 30)",
            "hsv(50% 10 10)",
            "rgb(-1 0 0)",
            "NaN,0,0",
            "256,1,1",
            "☃",
            "red velvet",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rgb_hsv_round_trip() {
        for rgb in (0..=0xffffff)
            .step_by(251)
            .chain([0xffffff, 0x808080, 0x000001])
        {
            assert_eq!(from_hsv(to_hsv(rgb)), rgb);
        }
    }
}
