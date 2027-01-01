// SPDX-License-Identifier: GPL-3.0-only
//! Reading, dialogue, ball play and other in-place gestures.
mod goodies;
mod hobbies;
pub mod impact;
pub mod pat;
pub use goodies::mallet;
pub const HOBBIES: [&str; 3] = ["listen", "bubbles", "sketch"];
pub const SOLO: [&str; 8] = [
    "roll", "paper", "book", "water", "game", HOBBIES[0], HOBBIES[1], HOBBIES[2],
];
pub const FOOD: [&str; 5] = ["cookie", "rice", "steak", "apple", "jerky"];
pub const PAIRS: [&str; 2] = ["talk", "play"];
struct Canvas<'a>(&'a mut [u32], usize);
impl Canvas<'_> {
    fn block(&mut self, x: i32, y: i32, ink: u32) {
        for j in 0..self.1 {
            let i = (y as usize * self.1 + j) * 34 * self.1 + x as usize * self.1;
            self.0[i..i + self.1].fill(ink);
        }
    }
    fn stamp(&mut self, x: i32, y: i32, rows: &[&str]) {
        for (dy, row) in rows.iter().enumerate() {
            for (dx, c) in row.bytes().enumerate() {
                let (x, y) = (x + dx as i32, y + dy as i32);
                if !(0..34).contains(&x) || !(0..34).contains(&y) {
                    continue;
                }
                let rgb = match c {
                    b'k' => 0x303247,
                    b'w' => 0xfff6e3,
                    b's' => 0xb3bed4,
                    b'r' => 0xf55d73,
                    b'b' => 0x59cafa,
                    b'g' => 0x64d99c,
                    b'y' => 0xffce66,
                    b'o' => 0xcb7548,
                    b'p' => 0xa587ff,
                    b'd' => 0x854752,
                    _ => continue,
                };
                self.block(x, y, 0xff000000 | rgb);
            }
        }
    }
}
pub fn base(p: &'static str) -> &'static str {
    match p {
        "dizzy" => "wow",
        "temper" => "angry",
        "hammer" | "pancake" => "idle",
        "hand" => "nuzzle",
        "play" | "highfive" => "happy",
        "peek" | "taste" => "idle",
        _ if SOLO.contains(&p) || FOOD.contains(&p) || p == "talk" => "idle",
        _ => p,
    }
}
// Find a cheek rather than hard-coding species colours. This also follows
// the small tint changes caused by the lamp and the chromatic palettes.
fn paw_tint(buf: &[u32], px: i32) -> u32 {
    for (x, y) in [(12, 25), (21, 25), (12, 26), (21, 26), (17, 24)] {
        let v = buf[((y * 34 * px + x) * px) as usize];
        if v >> 24 == 255 && (v & 0xffffff) > 0x222222 {
            return v;
        }
    }
    0xfffff6e3
}

pub struct Action<'a> {
    pub pose: &'a str,
    pub tick: i32,
    pub time: f32,
    pub left: bool,
    pub variant: usize,
    pub friend_gap: Option<f32>,
}
pub fn draw(buf: &mut [u32], px: i32, action: Action<'_>) {
    let Action {
        pose: p,
        tick: t,
        time,
        left,
        variant,
        friend_gap,
    } = action;
    if p == "taste" || FOOD.contains(&p) {
        goodies::animate(buf, px, p, time, left, variant, friend_gap);
        return;
    }
    let tint = if p == "highfive" {
        paw_tint(buf, px)
    } else {
        0
    };
    let mut c = Canvas(buf, px as usize);
    let beat = (t / 3) % 2;
    match p {
        "listen" => hobbies::listen(&mut c, t),
        "sketch" => hobbies::sketch(&mut c, t, variant),
        "bubbles" => hobbies::bubbles(&mut c, t, left),
        "paper" | "book" => {
            // The taskbar starts at row 30. Keep the spine on the desk as
            // the reader adjusts their grip and turns pages.
            let y = 23;
            let grip = i32::from((t + variant as i32) % 49 > 42);
            if p == "paper" {
                c.stamp(
                    9 + grip,
                    y,
                    &[
                        "sssssssksssssss",
                        "wkkkkkwkwwrrrww",
                        "wwwwwwwkwsssssw",
                        "wsswsswkwssssww",
                        "wsswsswkwwwwwww",
                        "wsswwwwkwsssssw",
                        "sssssssksssssss",
                    ],
                );
            } else {
                c.stamp(
                    10 + grip,
                    y,
                    &[
                        " bbbbb bbbbb ",
                        "bwwwwwbwwwwwb",
                        "bwssswbwssswb",
                        "bwwwwwbwsswwb",
                        "bwsswwbwwwwwb",
                        "bwwwwwkwwwwwb",
                        "bbbbbbkbbbbbb",
                    ],
                );
            }
            // Long pauses and uneven intervals keep a reader on one page.
            let q = (t + variant as i32 * 17) % 277;
            for turn in [67, 156, 268] {
                let age = q - turn;
                if (0..8).contains(&age) {
                    let dx = [0, 1, 2, 4, 6, 7, 8, 9][age as usize];
                    let lift = if (2..6).contains(&age) { 2 } else { 1 };
                    c.stamp(
                        21 + grip - dx,
                        y - lift,
                        &["sw", "sw", "sw", "sw", "sw", "sw"],
                    );
                }
            }
        }
        "water" => {
            let down = (t % 12 - 6).abs() / 2;
            let y = 22 + down.min(2);
            let x = 18 + down;
            c.stamp(
                x,
                y,
                &[
                    "wwwwww ", "w    ww", "wbbbbwb", "wbwb bww", "wbbbbww", "swwwws ",
                ],
            );
            if t % 12 < 6 {
                c.stamp(x + 2, y + 2, &["w    w", "wbbbbw"]);
            }
        }
        "game" => {
            c.stamp(
                10,
                24 + beat,
                &[
                    " kkkkkkkkkkk ",
                    "kkkskkkkkykkk",
                    "kkssskkkrkgkk",
                    "kkkskkkkkbkkk",
                    "kkk       kkk",
                ],
            );
            c.stamp(19 + beat, 25 + beat, &["w"]);
            c.stamp(
                12 + beat,
                14 - beat,
                &[" b   r   g ", "bbb rrr ggg", " b   r   g "],
            );
        }
        "dizzy" => {
            for i in 0..3 {
                let a = t as f32 * 0.55 + i as f32 * 2.094;
                c.stamp(
                    15 + (8. * a.cos()).round() as i32,
                    11 + (2. * a.sin()).round() as i32,
                    if i == 1 {
                        &[" b ", "bwb", " b "]
                    } else {
                        &[" y ", "ywy", " y "]
                    },
                );
            }
        }
        "temper" => c.stamp(
            21,
            10 + beat,
            &[" r r ", "rr rr", "     ", "rr rr", " r r "],
        ),
        "talk" => {
            let turn = t / 26;
            if turn % 2 == left as i32 {
                let age = t % 26;
                if age >= 24 {
                    return;
                }
                let topic = (variant + turn as usize / 2 * 3) % 10;
                let style = (variant / 10 + turn as usize) % 4;
                let tail = if left { 1 } else { -1 };
                let size = age.min((24 - age) * 2);
                c.stamp(17 + tail * 3, 15, &["w"]);
                if size < 2 {
                    return;
                }
                c.stamp(16 + tail * 2, 13, &["ww", "ss"]);
                if size < 4 {
                    return;
                }
                // Each scanline has its own half-width. Grow from the tail and
                // use the neighbouring rows to outline the stepped corners.
                let (rows, edge, fill) = match style {
                    0 => (
                        [3, 7, 8, 10, 10, 10, 10, 9, 8, 6, 3],
                        0xff8d9fc9,
                        0xffeffaff,
                    ),
                    1 => (
                        [7, 9, 10, 10, 10, 10, 10, 10, 10, 9, 7],
                        0xff6dbfa9,
                        0xffe4fff1,
                    ),
                    2 => (
                        [5, 8, 10, 9, 10, 11, 10, 9, 10, 8, 5],
                        0xffdf9362,
                        0xfffff6d5,
                    ),
                    _ => (
                        [4, 7, 9, 10, 10, 10, 10, 10, 9, 7, 4],
                        0xffcc87ac,
                        0xffffe9f1,
                    ),
                };
                let scale = size.min(8) - 3;
                for (i, &r) in rows.iter().enumerate() {
                    let y = 11 + (i as i32 - 10) * scale / 5;
                    let inner = if i == 0 || i == 10 {
                        0
                    } else {
                        rows[i - 1].min(rows[i + 1]).min(r - 1)
                    };
                    for x in -r * scale / 5..=r * scale / 5 {
                        let ink = if x.abs() > inner * scale / 5 || inner == 0 {
                            edge
                        } else {
                            fill
                        };
                        c.block(17 + x, y, ink);
                    }
                }
                if size < 9 {
                    return;
                }
                if style == 0 {
                    c.stamp(10, 0, &["  sss   sss", " swwwssswwws", "swwwwwwwwwwws"]);
                }
                if age % 8 < 4 {
                    c.stamp(28, 2, &[" y ", "ywy", " y "]);
                }
                let words: &[&[&str]] = &[
                    &[
                        " kk  kk  kk ",
                        "k k k  k k k",
                        "kkk k  k kkk",
                        "  k k  k   k",
                        "  k  kk    k",
                    ],
                    &[
                        " kkk   kkk ",
                        "    k     k",
                        "  kk    kk ",
                        "           ",
                        "  k     k  ",
                    ],
                    &[
                        "  bbbb   b ",
                        " bkbbbb bb ",
                        "bbbbbbbbb  ",
                        " bbbbbb bb ",
                        "  bbbb   b ",
                    ],
                    &[
                        " r r   r r ",
                        "rrrrr rrrrr",
                        "rrrrr rrrrr",
                        " rrr   rrr ",
                        "  r     r  ",
                    ],
                    &[
                        "      ppppp",
                        "         p ",
                        " kkk    p  ",
                        "  k    p   ",
                        " kkk  ppppp",
                    ],
                    &[
                        " k       k ",
                        "k   k k   k",
                        " k       k ",
                        "  k     k  ",
                        "    kkk    ",
                    ],
                    &[
                        "  yyyy   g  ",
                        " yoyyyy rrr ",
                        " yyoyoy rwrr",
                        " yyyoyy rrr ",
                        "  oooo   r  ",
                    ],
                    &["   sss  ", "  sssss ", " sssssss", " bbbbbbb", "  bbbbb "],
                    &[
                        " kkkkkkkkk ",
                        "kkskkkkkykk",
                        "kssskkkrkgk",
                        "kkskkkkkbkk",
                        "kkk     kkk",
                    ],
                    &["   rrr  ", "  rryyr ", "  ryybb ", "  yybbb ", "   bbb  "],
                    &[
                        " bbb  bbb ",
                        "bsssb bsssb",
                        "bsssb bsssb",
                        "bsssb bsssb",
                        " bbbbbbbbb ",
                    ],
                    &[
                        "  k  k   k ",
                        " k k k  k k",
                        "k   k  k   ",
                        "           ",
                        "  kkkkkkk  ",
                    ],
                    &[
                        "  yy    y  ",
                        " yy    yyy ",
                        " yy     y  ",
                        " yyy  y    ",
                        "  yyyy     ",
                    ],
                    &[
                        "   gggg   ",
                        "  g   g   ",
                        " grr  grr ",
                        "rrwrr rrwr",
                        " rrr  rrr ",
                    ],
                    &[
                        "  pppp   ",
                        "  p  p  b",
                        "  p  p   ",
                        "ppp bb   ",
                        "pp  bb   ",
                    ],
                    &[
                        "  s  s   ",
                        " s  s    ",
                        " ooooooo ",
                        " owwwo o ",
                        "  ooooo  ",
                    ],
                    &[
                        " k     k ",
                        "kkk   kkk",
                        "k kkkkk k",
                        "k b   b k",
                        " kkkrkkk ",
                    ],
                    &[
                        "  r    r  ",
                        "  rr  rr  ",
                        "   rrrr   ",
                        "  rr  rr  ",
                        "  r    r  ",
                    ],
                    &[
                        " ggg  ggg ",
                        "  gggggg  ",
                        "    gg    ",
                        "   oooo   ",
                        "    oo    ",
                    ],
                    &["   y   ", "  yyy  ", "yyyyyyy", " yyyyy ", " yy yy "],
                ];
                // Keep each reply related to the question, even across variant changes.
                let pairs = [
                    (0, 1),
                    (2, 16),
                    (7, 13),
                    (9, 11),
                    (12, 4),
                    (14, 3),
                    (6, 15),
                    (10, 17),
                    (18, 19),
                    (8, 5),
                ];
                let (ask, reply) = pairs[topic];
                let row = words[if turn % 2 == 0 { ask } else { reply }];
                c.stamp(17 - row[0].len() as i32 / 2, 4, row);
            }
        }
        "highfive" => {
            let sign = if left { -1 } else { 1 };
            let reach = (variant as f32 / 200.).round().clamp(8., 12.) as i32;
            let progress = match t {
                0..=2 => 0,
                3..=7 => t - 2,
                8..=10 => 5,
                11..=15 => 15 - t,
                _ => 0,
            };
            if progress > 0 {
                let x = 17 + sign * (6 + (reach - 7) * progress / 5);
                let y = 25 - progress;
                // A continuous arm grows out of the cheek, bends at the elbow
                // and ends one cell before the centre line.
                let x0 = 17 + sign * 5;
                for k in 0..=8 {
                    let xx = x0 + (x - x0) * k / 8;
                    let yy = 25 + (y - 25) * k * k / 64;
                    for dy in 0..2 {
                        for dx in -1..=0 {
                            c.block(xx + dx, yy + dy, tint);
                        }
                    }
                }
                for dy in -2..=1 {
                    for dx in -1..=0 {
                        c.block(x + dx, y + dy, tint);
                    }
                }
                c.block(x - 1, y - 2, 0xfff8f1e1);
            }
            if !left && (7..=14).contains(&t) {
                let x = 17 + reach;
                let y = 15 - (t - 7) / 2;
                c.stamp(x - 2, y - 2, &["  y  ", " ywy ", "yywyy", " ywy ", "  y  "]);
                c.stamp(x - 4, y + 1, &["y", " ", " b"]);
                c.stamp(x + 3, y, &[" b", "  ", " y"]);
            }
        }
        "peek" => {
            if (9..16).contains(&(t % 94)) {
                c.stamp(if left { 9 } else { 22 }, 13, &[" y ", "ywy", " y "]);
            }
        }
        "play" => {
            // One ball, two fixed hosts. Render on the nearer actor's surface,
            // handing it off halfway along the same continuous parabola.
            let gap = friend_gap.unwrap_or(20.).clamp(15.5, 24.5);
            let f = (time % 8.) / 8.;
            let outbound = (time as i32 / 8) % 2 == 0;
            let u = if outbound { f } else { 1. - f };
            let dir = if left { -1. } else { 1. };
            let q = if left { 1. - u } else { u };
            let pad = (gap * 0.35).min(7.6);
            c.stamp(
                (17. + dir * pad - 2.).round() as i32,
                22 - i32::from(q < 0.15),
                &[" yy ", "ywwy", " yy ", " oo "],
            );
            if left == (u >= 0.5) {
                let x = 17. + dir * (pad + q * (gap - 2. * pad));
                let y = 19. - (f * std::f32::consts::PI).sin() * 8.;
                c.stamp(
                    x.round() as i32 - 2,
                    y.round() as i32 - 2,
                    &[" rr ", "rwwr", "rryr", " rr "],
                );
            }
        }
        _ => {}
    }
}

/// Three recessed slots. Icons are drawn on the final grid to preserve small
/// details at fractional Windows display scales.
pub fn shelf(px: i32, food: &str, drag: Option<&str>) -> Vec<u32> {
    let mut out = vec![0; (34 * px * 34 * px) as usize];
    if drag.is_none() {
        let mut c = Canvas(&mut out, px as usize);
        for (x, y) in [(9, 0), (0, 17), (18, 17)] {
            for j in 0..16 {
                for i in 0..16 {
                    let dx = i.min(15 - i);
                    let dy = j.min(15 - j);
                    if dx + dy < 2 {
                        continue;
                    }
                    let ink = if dx == 0 || dy == 0 || dx + dy == 2 {
                        if j < 8 {
                            0xff8687b1
                        } else {
                            0xff585b85
                        }
                    } else if j == 1 {
                        0xff22243b
                    } else {
                        0xff323451
                    };
                    c.block(x + i, y + j, ink);
                }
            }
        }
    }
    goodies::shelf(&mut out, px, food, drag);
    if drag.is_none() || drag == Some("hand") {
        pat::icon(&mut out, px, drag.is_some());
    }
    out
}

#[test]
fn talk_bubbles_alternate_and_fit() {
    for variant in 0..80 {
        for tick in 0..52 {
            let mut buf = [0; 34 * 34];
            for left in [true, false] {
                draw(
                    &mut buf,
                    1,
                    Action {
                        pose: "talk",
                        tick,
                        time: 0.,
                        left,
                        variant,
                        friend_gap: Some(20.),
                    },
                );
                assert_eq!(
                    buf.iter().any(|&v| v != 0),
                    left == (tick >= 26) && tick % 26 < 24
                );
                buf.fill(0);
            }
        }
    }
}

// A pair of tiny tucked paws follows the belly through a sleepy turn.
// Keep them below the eyelids, even on the shortest sprites.
pub fn sleepy_paws(buf: &mut [u32], px: i32, paw: i32) {
    let p = px as usize;
    let tint = buf[(27 * 34 * p + 17) * p];
    if tint >> 24 != 255 {
        return;
    }
    let shadow = 0xff000000 | (((tint & 0xfcfcfc) >> 2) * 3);
    let light = 0xff000000 | (((tint & 0xfefefe) >> 1) + 0x7f7f7f);
    let mut c = Canvas(buf, p);
    let dx = paw.signum();
    let up = paw.abs();
    for i in [0, 1] {
        let x = 16 + dx * (if i == 0 { 1 } else { -4 }) + dx * (4 - up) / 2;
        let y = 28 - (up - 1) / 2 + i;
        for j in 0..3 {
            c.block(x + j, y, if j == 1 { light } else { tint });
            c.block(x + j, y + 1, shadow);
        }
    }
}
