//! Terminal QR rendering: two module rows per character row with ANSI
//! foreground/background colors, so it is true black-on-white whatever
//! the terminal theme — no qrencode dependency anymore.

use qrcode::{Color, EcLevel, QrCode};

pub fn render(url: &str) -> Option<String> {
    let code = QrCode::with_error_correction_level(url.as_bytes(), EcLevel::L).ok()?;
    let width = code.width();
    let colors = code.to_colors();
    let quiet = 2usize;
    let size = width + quiet * 2;
    let dark = |x: usize, y: usize| -> bool {
        if x < quiet || y < quiet || x >= quiet + width || y >= quiet + width {
            false // quiet zone is light
        } else {
            colors[(y - quiet) * width + (x - quiet)] == Color::Dark
        }
    };

    let mut out = String::new();
    let mut y = 0;
    while y < size {
        let mut current: Option<(bool, bool)> = None;
        for x in 0..size {
            let top = dark(x, y);
            let bottom = if y + 1 < size { dark(x, y + 1) } else { false };
            if current != Some((top, bottom)) {
                // ▀ paints the top half with fg, bottom half with bg.
                let fg = if top { 30 } else { 97 }; // black / bright white
                let bg = if bottom { 40 } else { 107 };
                out.push_str(&format!("\x1b[{fg};{bg}m"));
                current = Some((top, bottom));
            }
            out.push('▀');
        }
        out.push_str("\x1b[0m\n");
        y += 2;
    }
    Some(out)
}
