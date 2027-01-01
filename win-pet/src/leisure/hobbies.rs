// SPDX-License-Identifier: GPL-3.0-only
//! Small silent desk pastimes. Coordinates use the 34-cell sprite grid.
use super::Canvas;

pub(super) fn listen(c: &mut Canvas<'_>, t: i32) {
    let y = if matches!(t % 12, 0 | 1 | 6) { 16 } else { 15 };
    c.stamp(
        8,
        y,
        &[
            "     kkkkkkkk     ",
            "   kkppwwwwppkk   ",
            "  kppkkkkkkkkppk  ",
            " kpk          kpk ",
            " ksk          ksk ",
            " ksk          ksk ",
            " kkk          kkk ",
        ],
    );
    for x in [7, 23] {
        c.stamp(x, y + 6, &[" kk ", "kppk", "kwpk", "kbpk", " kk "]);
        if t % 6 < 3 {
            c.stamp(x + 1, y + 8, &["ww"]);
        }
    }
    for (start, x) in [(0, 3), (11, 25), (21, 14)] {
        let age = (t + start) % 33;
        if age >= 18 {
            continue;
        }
        let x = x + (age as f32 * 0.42).sin().round() as i32;
        let y = 12 - age / 2;
        match age {
            0..=2 => c.stamp(x + 2, y + 2, &["b"]),
            15.. => c.stamp(x + 1, y, &[" y ", "ywy", " y "]),
            _ if start == 11 => c.stamp(x, y, &["  pppp", "  p  p", "  p  p", " pp pp", " pp pp"]),
            _ => c.stamp(x, y, &["  b ", "  bb", "  b ", " bb ", " bb "]),
        }
    }
}

pub(super) fn bubbles(c: &mut Canvas<'_>, t: i32, left: bool) {
    let age = t % 44;
    let x = if left { 8 } else { 22 };
    let y = if !(7..=36).contains(&age) { 25 } else { 23 };
    c.stamp(x, y, &[" yy ", "y  y", " yy ", "  o ", "  o "]);
    c.stamp(
        if left { 4 } else { 26 },
        25,
        &[" kkk ", "kwwwk", "kbbbk", "kpppk", " kkk "],
    );
    for (lag, side) in [(0, 1), (8, -1), (17, 1)] {
        let a = age - lag - 6;
        if !(0..=21).contains(&a) {
            continue;
        }
        let drift = ((a as f32 * 0.24).sin() * 2.).round() as i32;
        let bx = x + 2 + side * (a / 5 + drift);
        let by = 23 - a;
        match a {
            0..=2 => c.stamp(bx - 1, by - 1, &["wb", "bp"]),
            3..=6 => c.stamp(bx - 2, by - 2, &[" bb ", "bw b", "p  b", " pp "]),
            7..=17 if lag == 0 => c.stamp(
                bx - 3,
                by - 3,
                &[
                    "  bbb  ", " bww b ", "bw    b", "b     b", "p     g", " p  gg ", "  ppp  ",
                ],
            ),
            7..=17 => c.stamp(
                bx - 2,
                by - 2,
                &[" bbb ", "bw  b", "p   b", "p  gb", " ppp "],
            ),
            18..=19 => c.stamp(
                bx - 3,
                by - 3,
                &[
                    "   b   ", " w   b ", "       ", "p     g", "       ", " p   g ", "   p   ",
                ],
            ),
            _ => c.stamp(bx - 2, by - 1, &[" w  b", "p    "]),
        }
    }
}

pub(super) fn sketch(c: &mut Canvas<'_>, t: i32, variant: usize) {
    let age = t % 82;
    c.stamp(
        10,
        22,
        &[
            "  oooooooooo  ",
            " okwwwwwwwwko ",
            " okwwwwwwwwko ",
            " okwwwwwwwwko ",
            " okwwwwwwwwko ",
            " okwwwwwwwwko ",
            " okwwwwwwwwko ",
            "  oooooooooo  ",
        ],
    );
    let art = match (variant + t as usize / 82) % 4 {
        0 => [" rr  rr ", "rrrrrrrr", " rrrrrr ", "  rrrr  ", "   rr   "],
        1 => [" gg  gg ", "  gggg  ", "   gg   ", "  oooo  ", "   oo   "],
        2 => ["  bbb   ", " bbbbb b", "bkbbbbbb", " bbbbb b", "  bbb   "],
        _ => [" p    p ", " pppppp ", "pkppppkp", "ppprrppp", " pppppp "],
    };
    for (j, line) in art.iter().enumerate() {
        let end = (age - j as i32 * 10).clamp(0, 8) as usize;
        c.stamp(13, 23 + j as i32, &[&line[..end]]);
    }
    if age < 50 {
        c.stamp(
            13 + (age % 10).min(7),
            18 + age / 10,
            &["    rr", "   yyr", "  yy  ", " yy   ", "oy    ", "k     "],
        );
    } else {
        c.stamp(24, 23, &["rr", "yy", "yy", "yy", "oy", " k"]);
        if age < 65 {
            c.stamp(24, 18, &["  y  ", "  w  ", "ywwwy", "  w  ", "  y  "]);
        }
    }
}
