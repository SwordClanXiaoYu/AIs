// SPDX-License-Identifier: GPL-3.0-only
// Based on Obsidian Prism, Copyright (C) 2026 RMvdesi. See NOTICE and THIRD_PARTY_NOTICES.md.
// Modified by AIs on 2026-12-26: Rust/Win32 adaptation and additional mascot support.
//! The two local silhouettes use the atlas grid, palette indices and baseline.
use crate::atlas_data::CHAR_HASH;
use crate::rig::{ClipOpts, Layer, LayerPixels, Species};

const BUDDY: &[&str] = &[
    "    hhh   ll    ",
    "     llg gll    ",
    "       ggg      ",
    "        g       ",
    "   llllllllll   ",
    "  llllllllllll  ",
    "  llllllllllll  ",
    "  llllllllllll  ",
    "llllllllllllllll",
    "ll llllhhllll ll",
    "   llllhhllll   ",
    "    ll    ll    ",
    "    gg    gg    ",
];
// Tray version has baked eyes. Desktop eyes come from the shared face atlas.
pub const FISH: &[&str] = &[
    "      gggg      ",
    "    llllllll    ",
    "  llllllllllll  ",
    " lllldlllldllll ",
    " lllldlllldllll ",
    "llllllllllllllll",
    " llhhwwwwwwhhll ",
    "   hwwwwwwwwh   ",
    "     wwwwww     ",
];

pub fn color(c: u8, fish: bool) -> u32 {
    match c {
        b'd' => 0xff141413,
        b'w' => 0xffe5f6fc,
        b'g' => {
            if fish {
                0xff5dadd9
            } else {
                0xff419f70
            }
        }
        b'h' => {
            if fish {
                0xffbce9fa
            } else {
                0xffa4e8ae
            }
        }
        b'l' => {
            if fish {
                0xff8ed5f4
            } else {
                0xff65ce94
            }
        }
        _ => 0,
    }
}
pub fn body(sp: Species, pose: &str, t: u64, opts: ClipOpts) -> Layer {
    let fish = sp == Species::Fish;
    let art = if fish { FISH } else { BUDDY };
    let sleep = matches!(pose, "sleep" | "loaf");
    let mut grid = vec![0; 22 * 13];
    for (y, row) in art.iter().enumerate() {
        for (x, c) in row.bytes().enumerate() {
            let col = match c {
                b'l' | b'd' => CHAR_HASH,
                b'w' => 21,
                b'g' => 22,
                b'h' => 25,
                _ => continue,
            };
            let mut gy = 13 - art.len() + y;
            if !fish && y < 3 && opts.breath {
                gy += 1;
            }
            if !fish && y == 12 && pose == "walk" && (x < 8) == ((t / 2) % 2 == 0) {
                gy -= 1;
            }
            if !fish
                && !(2..14).contains(&x)
                && matches!(pose, "happy" | "write" | "wave" | "chatGreet")
            {
                gy -= 1 + (t % 2) as usize;
            }
            grid[gy * 22 + 3 + x] = col;
        }
    }
    if fish {
        // Split fin, kept clear of the shared eyes and belly.
        let sway = if sleep {
            -1
        } else {
            [0, -1, 0, 1][(t / 2 % 4) as usize]
        };
        for (j, row) in ["   l", "  ll", "lll ", " ll ", "  ll", "   l"]
            .iter()
            .enumerate()
        {
            for (x, c) in row.bytes().enumerate() {
                if c == b'l' {
                    let xx = if opts.dir_left { 18 + x } else { 3 - x };
                    grid[(j as i32 + 6 + sway) as usize * 22 + xx] = if x == 3 || x == 2 && j == 4 {
                        22
                    } else {
                        CHAR_HASH
                    };
                }
            }
        }
    }
    let sink = if sleep && fish {
        1
    } else if sleep {
        2
    } else if pose == "squash" || opts.breath {
        1
    } else {
        0
    };
    for _ in 0..sink {
        grid.copy_within(0..11 * 22, 22);
        grid[..22].fill(0);
    }
    Layer {
        ox: -3,
        oy: -3,
        w: 22,
        h: 13,
        grounded: false,
        rigid: false,
        is_sym: false,
        data: LayerPixels::Owned(grid),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn consistent_faces() {
        for sp in [Species::Fish, Species::Buddy] {
            for pose in ["idle", "sleep", "happy", "write", "walk"] {
                for tick in 0..8 {
                    let layer = body(sp, pose, tick, ClipOpts::default());
                    if let LayerPixels::Owned(data) = layer.data {
                        assert!(data.contains(&CHAR_HASH));
                        assert!(data.contains(&22));
                        assert!(data.contains(&25));
                        assert!(data[12 * 22..].iter().any(|&c| c != 0));
                    }
                }
            }
        }
    }
}
