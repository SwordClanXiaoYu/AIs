// SPDX-License-Identifier: GPL-3.0-only
//! Food uses the same grid as the actor, with separate icons, bites and crumbs.
//! The inflatable mallet has a finer grid so its rotation reads smoothly.
use super::FOOD;

type Tile = &'static [&'static str];
// Ink at the bottom, reflected colour along the side, light from the upper left.
fn pigment(ch: u8) -> u32 {
    0xff000000
        | match ch {
            b'k' => 0x514667,
            b'd' => 0x713e4b,
            b't' => 0xa65342,
            b'o' => 0xe8863e,
            b'f' => 0xffb55c,
            b'y' => 0xffda74,
            b'c' => 0xffefae,
            b'w' => 0xfff8ec,
            b's' => 0xffd4be,
            b'r' => 0xf44963,
            b'p' => 0xff8b9c,
            b'v' => 0xc83359,
            b'm' => 0x923354,
            b'g' => 0x49bd72,
            b'l' => 0xb0ec80,
            b'j' => 0x29816b,
            b'b' => 0xa6b6e0,
            b'u' => 0xe0edff,
            b'a' => 0x73dfef,
            b'h' => 0x2fabcc,
            b'i' => 0x4679b5,
            b'n' => 0x4c5385,
            b'e' => 0xa27769,
            _ => return 0,
        }
}
// Each character below is exactly one mascot pixel, including during a bite.
// A little more space on the shelf lets each icon keep a distinct silhouette.
const COOKIE: Tile = &[
    "   tttt",
    "  tyccyt",
    " tycyydfo",
    "tyydfyffot",
    "tcyfffdfft",
    "tyffdyffot",
    " tfdyffoo",
    "  tofoot",
    "   tttt",
];
const RICE: Tile = &[
    "    uuu",
    "  uwwwwuu",
    " uwwuwwwuu",
    "uwwwwuuwwub",
    "haaaaaaaaah",
    " iuwuuwuuh",
    "  ihaaahi",
    "   iiiii",
    "    bbb",
];
const STEAK: Tile = &[
    "   tttt",
    "  tyffot",
    " tyfotfot",
    "tyotfoott",
    "tffootott",
    "toffotot",
    " toootttsuw",
    "  tttt  uuw",
    "         ub",
];
const APPLE: Tile = &[
    "    d lgg",
    "    dggh",
    "  ppmr r",
    " rpprrrrv",
    "rpwprrrrv",
    "rpprrrrrv",
    "rrrrrrrvv",
    " vrrrrvv",
    "  vvmvv",
];
const JERKY: Tile = &[
    "    oto",
    "  ocyyfo  o",
    " oycyoffotf",
    "oydffyfyoft",
    " oftfofooto",
    "  otfoft  o",
    "    tto",
];
const BITES: [Tile; 5] = [
    &["  ooo", " oyydf", "oydfffo", "ofyfdfo", " oodfo", "  ttt"],
    &["  uwu", " uwwuu", "wwuwuwb", "aaaaaah", " iuwuh", "  ihh"],
    &["  ttt", " oyffo", "tyotfot", "tffoot", " tootuw", "  tt  u"],
    &["   dg", " rprrr", "rpwrrrv", "rprrrrv", " vrrrv", "  vmv"],
    &["  oyy   f", " ycyffoto", "fdfyffoot", " ofofot f", "  ttt"],
];
const MORSELS: [Tile; 5] = [
    &[" yy ", "ydff", "ffdo", " oo "],
    &[" ww ", "wuww", "uuub"],
    &[" oo ", "ofot", "tfoo", " tt "],
    &["  g ", "rprr", "rrrv", " vv "],
    &[" yo f", "fdfoo", " ot f"],
];
// Ribbed balloon mallet with a star badge, glossy end caps and a striped grip.
const MALLET: Tile = &[
    "   mmm   mmmmmmmm   mmm",
    "  mpspm mppssssppm mpspm",
    " mpsssmmpprrccrrpmmpssspm",
    " mpwwpmrprrycyrrrpmppwwpm",
    "mpswprmryyyyyyyyyrmrpwspm",
    "mprrrrmrrcyyyyycrrmrrprrm",
    "mrrrrrmrrryyyyyrrrmrrrrrm",
    "mrrrvrmrryyrrryyrrmrvvrrm",
    " mvvrvmvrrrrrrrrvvmvrvvm",
    " mvvvvmvvvvvvvvvvvmvvvvm",
    "  mvvmmvvvvvvvvvvvmmvvm",
    "   mm  mmmmmmmmmmm  mm",
    "         dccyyyd",
    "         dyyyfod",
    "          nnnnn",
    "          nwahn",
    "          naahn",
    "          nahin",
    "          nhian",
    "          niwan",
    "          nwaan",
    "          nahin",
    "          nhian",
    "         dyyyyyd",
    "         doffood",
    "          ddddd",
];
fn snack(name: &str) -> Tile {
    match name {
        "cookie" => COOKIE,
        "rice" => RICE,
        "steak" => STEAK,
        "apple" => APPLE,
        _ => JERKY,
    }
}

// Positions use the same 34x34 stage as the body. Snap the boundaries of
// each source pixel rather than filtering edges on non-integer display scales.
struct Paint<'a> {
    out: &'a mut [u32],
    px: f32,
    n: usize,
}
impl<'a> Paint<'a> {
    fn new(out: &'a mut [u32], px: i32) -> Self {
        Self {
            out,
            px: px as f32,
            n: 34 * px as usize,
        }
    }
    fn edge(&self, q: f32) -> usize {
        (q * self.px).round().clamp(0., self.n as f32) as usize
    }
    fn dot(&mut self, x: f32, y: f32, w: f32, h: f32, ch: u8) {
        let ink = pigment(ch);
        if ink == 0 {
            return;
        }
        let (a, b) = (self.edge(x), self.edge(x + w));
        for j in self.edge(y)..self.edge(y + h) {
            self.out[j * self.n + a..j * self.n + b].fill(ink);
        }
    }
    fn tile(&mut self, tile: Tile, x: f32, y: f32, scale: f32) {
        let width = tile.iter().map(|r| r.len()).max().unwrap_or(0) as f32;
        let x = x - width * 0.5 * scale;
        let y = y - tile.len() as f32 * 0.5 * scale;
        for (j, row) in tile.iter().enumerate() {
            for (i, ch) in row.bytes().enumerate() {
                self.dot(x + i as f32 * scale, y + j as f32 * scale, scale, scale, ch);
            }
        }
    }
    fn meal(&mut self, tile: Tile, x: f32, y: f32, bites: i32, bowl: bool) {
        let width = tile.iter().map(|r| r.len()).max().unwrap_or(0) as f32;
        let x = (x - width / 2.).round();
        let y = (y - tile.len() as f32 / 2.).round();
        for (j, row) in tile.iter().enumerate() {
            for (i, ch) in row.bytes().enumerate() {
                if ch == b' ' {
                    continue;
                }
                let (a, b) = (i as i32, j as i32);
                if bowl {
                    if b < 3 && b < bites {
                        continue;
                    }
                } else if (bites >= 1 && a + b < 4)
                    || (bites >= 2 && width as i32 - a + b < 5)
                    || (bites >= 3 && a < 3)
                {
                    continue;
                }
                self.dot(x + a as f32, y + b as f32, 1., 1., ch);
            }
        }
    }
    fn spark(&mut self, x: f32, y: f32, scale: f32) {
        self.dot(x - scale * 0.5, y - scale * 1.5, scale, scale * 3., b'y');
        self.dot(x - scale * 1.5, y - scale * 0.5, scale * 3., scale, b'y');
        self.dot(x - scale * 0.5, y - scale * 0.5, scale, scale, b'w');
    }
    /// Find the upper surface underneath the inflated end cap. A single
    /// sparkle cannot move the grip. A sprout and a fish have different crowns.
    fn crown(&self, covered: bool) -> f32 {
        let p = self.px as usize;
        let mid = if covered { 23 } else { 16 };
        let above = (14 * p..30 * p).find(|&y| {
            self.out[y * self.n + (mid - 4) * p..y * self.n + (mid + 4) * p]
                .iter()
                .filter(|&&ink| ink >> 24 > 128)
                .count()
                >= 2 * p
        });
        above.unwrap_or(21 * p) as f32 / self.px
    }

    fn mallet(&mut self, ms: f32, covered: bool) {
        use super::impact::{smooth, CONTACT_MS, RETRACT_MS};
        if ms >= RETRACT_MS {
            return;
        }
        let age = ms - CONTACT_MS;
        let wind = smooth(ms / 98.);
        let down = ((ms - 98.) / (CONTACT_MS - 98.)).clamp(0., 1.);
        let strike = down * down;
        let lift = smooth((age - 46.) / 218.);
        let press = smooth(age / 32.) * (1. - smooth((age - 32.) / 80.));
        let angle = (12. + 25. * wind) * (1. - strike) - 90. * strike - 4. * press + 96. * lift;
        let (sn, cs) = angle.to_radians().sin_cos();
        let size = if covered { 0.37 } else { 0.52 }
            * (0.68 + 0.32 * smooth(ms / 90.))
            * (1. - 0.88 * smooth((ms - 410.) / 110.));
        let cap_x = size * (1. - 0.18 * press);
        let cap_y = size * (1. + 0.07 * press);
        let crown = self.crown(covered);
        let reach = strike * (1. - lift);
        let gx = if covered {
            // Swing along the outside cheek, keeping the rider's eyes clear.
            24.7 - 3.5 * sn.max(0.) + 16.4 * cap_y * (-sn).max(0.)
        } else {
            21.7 - 2.4 * sn.max(0.) + 2.7 * reach
        };
        // When the body gives way, follow the new crown on the very same
        // sample. A soft end cap flattens against it and then rolls away.
        let clearance = if age < 0. { -0.55 } else { 0.35 };
        let arc = if covered { 18.1 } else { 16.2 };
        let gy = arc * (1. - reach) + (crown - 12.5 * cap_x + clearance) * reach - 1.3 * lift;
        // Leave headroom on the way in, even when aiming at the sprout.
        let gy = gy.max(0.55 + 12.5 * sn.abs() * cap_x + 23. * cs.max(0.) * cap_y);
        for j in 0..60 {
            for i in 0..68 {
                let (x, y) = (i as f32 / 2., j as f32 / 2.);
                let (dx, dy) = (x + 0.25 - gx, y + 0.25 - gy);
                let col = (12.5 + (cs * dx + sn * dy) / cap_x).floor() as i32;
                let row = (23. + (-sn * dx + cs * dy) / cap_y).floor() as i32;
                if col < 0 || row < 0 {
                    continue;
                }
                if let Some(&ink) = MALLET
                    .get(row as usize)
                    .and_then(|r| r.as_bytes().get(col as usize))
                {
                    self.dot(x, y, 0.5, 0.5, ink);
                }
            }
        }
        if (0. ..210.).contains(&age) {
            let t = age / 210.;
            let d = t * (2. - t);
            let r = 1. - 0.72 * t;
            if covered {
                // Sparks fan out beside the point of contact, away from the rider.
                self.spark(27.5 + 4. * d, 24.5 - 4. * d, 0.90 * r);
                self.spark(28.5 + 3.5 * d, 26. + 0.5 * d, 0.55 * r);
                self.spark(26. + 1.5 * d, 19. - 3.5 * d, 0.67 * r);
            } else {
                self.spark(9. - 5.5 * d, 21. - 4. * d, 0.93 * r);
                self.spark(11. - 4. * d, 23. - 1.5 * d, 0.57 * r);
                self.spark(22. + 4.5 * d, 20. - 3.5 * d, 0.73 * r);
            }
        }
    }
}

pub(super) fn shelf(out: &mut [u32], px: i32, food: &str, drag: Option<&str>) {
    let mut c = Paint::new(out, px);
    if let Some(p) = drag {
        if p == "hammer" {
            c.tile(MALLET, 17., 17., 0.77)
        } else if p != "hand" {
            c.meal(snack(p), 17., 17., 0, false)
        }
    } else {
        c.tile(MALLET, 8., 25., 0.52);
        c.meal(snack(food), 26., 25., 0, false);
    }
}

pub fn mallet(out: &mut [u32], px: i32, ms: f32, covered: bool) {
    Paint::new(out, px).mallet(ms, covered);
}

pub(super) fn animate(
    out: &mut [u32],
    px: i32,
    p: &str,
    t: f32,
    left: bool,
    variant: usize,
    friend_gap: Option<f32>,
) {
    let mut c = Paint::new(out, px);
    let sign = if left { -1. } else { 1. };
    let tasting = p == "taste";
    let index = if tasting {
        variant.min(4)
    } else {
        FOOD.iter().position(|&s| s == p).unwrap_or(0)
    };
    if !tasting && t < 29. {
        let cycle = t % 8.;
        let lift = if (1.0..7.).contains(&cycle) {
            ((cycle - 1.) * std::f32::consts::PI / 6.).sin()
        } else {
            0.
        };
        let bites = ((t + 2.) / 8.).floor() as i32;
        c.meal(
            BITES[index],
            17. + sign * (3. - 1.5 * lift),
            27.25 - 0.9 * lift,
            bites,
            index == 1,
        );
        if bites > 0 && cycle <= 2. {
            c.dot(15. - cycle.round(), 26. + cycle.round(), 1., 1., b'y');
            c.dot(
                18. + cycle.round(),
                25. + (cycle * 1.5).round(),
                1.,
                1.,
                b'w',
            );
        }
    }
    if let Some(gap) = friend_gap {
        let f = (t - 10.) / 11.;
        if (0.0..=1.0).contains(&f) && tasting == (f >= 0.5) {
            let u = if tasting { 1. - f } else { f };
            let x = 17. + sign * (3. + (gap - 6.) * u);
            let y = 25. - (f * std::f32::consts::PI).sin() * 10.;
            c.meal(MORSELS[index], x, y, 0, false);
        }
    }
    if t > if tasting { 21. } else { 24. } {
        let dt = t - if tasting { 21. } else { 24. };
        c.meal(
            &[" r r ", "rpprr", " rrv ", "  v  "],
            20.,
            16. - dt * 0.49,
            0,
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn food_and_crumbs_stay_on_the_body_grid() {
        for px in [3, 4, 5, 8] {
            let n = (34 * px) as usize;
            let mut buf = vec![0; n * n];
            let cell = px as usize;
            for (v, &p) in FOOD.iter().enumerate() {
                for k in 0..36 {
                    buf.fill(0);
                    if k == 0 {
                        shelf(&mut buf, px, p, Some(p));
                    } else {
                        animate(&mut buf, px, p, k as f32 * 0.86, false, v, Some(19.25));
                    }
                    assert!(buf.iter().any(|&v| v != 0));
                    // A food pixel is one complete cell, at every DPI.
                    for (y, row) in buf.chunks(n).enumerate() {
                        if y % cell > 0 {
                            assert_eq!(row, &buf[(y - 1) * n..y * n]);
                        } else {
                            assert!(row
                                .chunks(cell)
                                .all(|chunk| chunk.iter().all(|&c| c == chunk[0])));
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn the_mallet_never_hits_the_canvas_boundary() {
        for px in [3, 5, 8] {
            let n = (34 * px) as usize;
            let mut buf = vec![0; n * n];
            for tick in 0..208 {
                buf.fill(0);
                mallet(&mut buf, px, (tick % 104) as f32 * 5., tick >= 104);
                assert!(buf.iter().any(|&p| p != 0), "invisible mallet {px} {tick}");
                assert!(buf[..n].iter().all(|&p| p == 0), "top {px} {tick}");
                assert!(
                    buf.chunks(n).all(|r| r[0] == 0 && r[n - 1] == 0),
                    "sides {px} {tick}"
                );
            }
        }
    }
}
