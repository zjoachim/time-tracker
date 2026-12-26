//! Render the program's procedural clock icon to stdout for `tools/gen_icon.py`.
//!
//! This compiles the real `src/iconart.rs` renderer directly (no copy of the
//! drawing code), so the frames packed into `assets/time-tracker.ico` are
//! pixel-for-pixel what the app draws for its window/tray icons.
//!
//! Zero dependencies; build and run from the `v4/` directory:
//!   rustc --edition=2024 -O tools/icon_render.rs -o target/icon-gen/icon_render.exe
//!   target/icon-gen/icon_render.exe > target/icon-gen/frames.bin
//!
//! Output container (all integers little-endian):
//!   magic  : 8 bytes  b"TTIRAW1\0"
//!   count  : u32      number of frames
//!   frames : count x { size: u32, byte_len: u32, rgba: [u8; byte_len] }
//!            RGBA is straight alpha, top-down, row-major, 4 bytes per pixel.

#![allow(dead_code)] // iconart.rs also exposes icon_bgra, unused by this exporter

#[path = "../src/iconart.rs"]
mod iconart;

use std::io::{self, Write};

/// Keep in sync with SIZES in `tools/gen_icon.py`.
const SIZES: &[u32] = &[16, 20, 24, 32, 48, 64, 128, 256];

fn main() {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"TTIRAW1\0");
    out.extend_from_slice(&(SIZES.len() as u32).to_le_bytes());
    for &size in SIZES {
        let rgba = iconart::icon_rgba(size);
        assert_eq!(rgba.len(), (size as usize) * (size as usize) * 4, "unexpected RGBA length for {size}px");
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(rgba.len() as u32).to_le_bytes());
        out.extend_from_slice(&rgba);
    }
    let mut stdout = io::stdout().lock();
    stdout.write_all(&out).expect("write frames to stdout");
    stdout.flush().expect("flush frames");
}
