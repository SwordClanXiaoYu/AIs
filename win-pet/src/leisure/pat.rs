// SPDX-License-Identifier: GPL-3.0-only
//! Soft, palm-down pixel mitt. Contact is always above the eyes.
use std::f32::consts::TAU;

pub const AUTO_MS: f64 = 3400.;
const WITHDRAW_MS: f64 = 510.;

#[derive(Clone, Copy)]
pub struct Pat {
    begin: f64,
    end: f64,
    held: bool,
    guided: bool,
    cursor: f32,
    velocity: f32,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
impl Pat {
    pub fn new(now: f64, held: bool) -> Self {
        Self {
            begin: if held { now - 195. } else { now },
            end: if held { f64::INFINITY } else { now + AUTO_MS },
            held,
            guided: held,
            cursor: 0.,
            velocity: 0.,
        }
    }
    pub fn guide(&mut self, x: f32) {
        if self.held {
            let delta = x.clamp(-1., 1.) - self.cursor;
            self.cursor += delta * 0.38;
            self.velocity = 0.75 * self.velocity + 0.25 * delta.abs().min(1.);
        }
    }
    pub fn release(&mut self, now: f64) {
        if self.held {
            self.held = false;
            self.end = now.max(self.begin + 600.) + WITHDRAW_MS;
        }
    }
    pub fn deadline(&self) -> f64 {
        self.end
    }
    pub fn done(&self, now: f64) -> bool {
        now >= self.end
    }
    pub fn frame(&self, now: f64) -> u32 {
        ((now - self.begin) / 16.).max(0.) as u32
    }
    fn pose(&self, now: f64) -> Contact {
        let t = (now - self.begin) as f32 / 1000.;
        let left = (self.end - now) as f32 / 1000.;
        let reach = smooth(t / 0.28) * smooth(left / 0.44);
        let contact = smooth((t - 0.12) / 0.23) * smooth((left - 0.29) / 0.19);
        let a = (t - 0.25) * TAU / 0.91;
        // The hand leads, the soft body follows, then settles with a damped overshoot.
        let rebound = (0.36 - left).max(0.);
        let spring = (rebound * 26.).sin() * (-8.5 * rebound).exp();
        let pressure =
            (0.17 + 0.105 * (a - 0.7).cos() + 0.06 * self.velocity) * contact - 0.14 * spring;
        let rub = (a.sin() * if self.guided { 0.48 } else { 1.0 } + 1.05 * self.cursor)
            .clamp(-1.45, 1.45);
        Contact {
            reach,
            pressure,
            rub,
            sway: (0.65 * (a - 0.55).sin() + self.cursor * 0.75) * contact,
            time: t,
        }
    }
}
#[derive(Clone, Copy)]
struct Contact {
    reach: f32,
    pressure: f32,
    rub: f32,
    sway: f32,
    time: f32,
}

// A single palm silhouette. No opposed digit or bottom layer under the face.
// The short blue cuff trails the travelling palm by a fraction of a beat.
const MITT: [&str; 13] = [
    "       ooooooooo         ",
    "   oooowwwwwwwwwooo      ",
    "  obbbowwwwwwwwwwwwoo    ",
    "  obhhowwwwwwwwwwwwwwo   ",
    " obhhbowwwwwwwwwwwsssoo  ",
    " obbbbowwwwwwwwwwwwwwwoo ",
    " obhbowwwwwwwwwwwwwwwwwo ",
    " obbbowwwwwwwwwwwwsssso  ",
    "  ooooswwwwwwwwwwwwwwwo  ",
    "      osswwwwwwwwwwwwso  ",
    "       ooswwwsssssssso   ",
    "         oswsoooooooo    ",
    "          ooo            ",
];
fn stamp_mitt(buf: &mut [u32], n: usize, unit: f32, cx: f32, contact: f32, rock: f32) {
    for (j, line) in MITT.iter().enumerate() {
        for (i, ch) in line.bytes().enumerate() {
            let ink = match ch {
                b'o' => 0xff585e89,
                b'w' => 0xfffff9f1,
                b's' => 0xffbdc9ec,
                b'h' => 0xffb8f1ff,
                b'b' => 0xff82bcf4,
                _ => continue,
            };
            let x_at =
                |i: usize| (cx + (i as f32 - 14.) * unit).round().clamp(0., n as f32) as usize;
            let shift = rock * (i as f32 - 14.) / 12.;
            let y_at = |j: usize| {
                (contact + (j as f32 - 13. + shift) * unit)
                    .round()
                    .clamp(0., n as f32) as usize
            };
            for y in y_at(j)..y_at(j + 1) {
                buf[y * n + x_at(i)..y * n + x_at(i + 1)].fill(ink);
            }
        }
    }
}
pub fn icon(buf: &mut [u32], px: i32, drag: bool) {
    let unit = px as f32 * if drag { 0.77 } else { 0.60 };
    let x = 17. * px as f32 + 1.5 * unit;
    let y = if drag { 17. } else { 8. } * px as f32 + 6.5 * unit;
    stamp_mitt(buf, (34 * px) as usize, unit, x, y, 0.);
}

fn heart(buf: &mut [u32], n: usize, x: f32, y: f32, scale: f32) {
    for (j, row) in [
        " rr rr ", "rwwrrrr", "rrrrrrr", " rrrrr ", "  rrr  ", "   r   ",
    ]
    .iter()
    .enumerate()
    {
        for (i, b) in row.bytes().enumerate() {
            let color = match b {
                b'w' => 0xffffdfce,
                b'r' => 0xffff718d,
                _ => continue,
            };
            let at = |o: f32, k: usize| (o + scale * k as f32).round().clamp(0., n as f32) as usize;
            for yy in at(y, j)..at(y, j + 1) {
                buf[yy * n + at(x, i)..yy * n + at(x, i + 1)].fill(color);
            }
        }
    }
}

/// Read the real silhouette, then compress it against the floor. Every source
/// row stays attached to its neighbours, so the eyes move with the cheeks.
pub fn render(
    buf: &mut [u32],
    tmp: &mut [u32],
    px: i32,
    pat: Pat,
    now: f64,
    covered: bool,
    before_mitt: impl FnOnce(&[u32]),
) {
    let p = pat.pose(now);
    let n = (34 * px) as usize;
    let foot = 30 * px as usize;
    let unit = px as f32 * 0.5;
    let center = n / 2;
    let crown = (0..foot)
        .find(|&y| {
            buf[y * n + center - 4 * px as usize..y * n + center + 4 * px as usize]
                .iter()
                .filter(|&&c| c >> 24 > 128)
                .count()
                >= 5 * px as usize
        })
        .unwrap_or(21 * px as usize);
    let body_h = (foot - crown) as f32;
    let sy = 1. - p.pressure;
    let sx = 1. + p.pressure * 0.65;
    let contact = foot as f32 - body_h * sy;
    // Use an unused row under the feet for the lookup table. No allocations
    // in the per-frame deformation loop, even when stroking several actors.
    let (src_pixels, scratch) = tmp.split_at_mut(foot * n);
    src_pixels.copy_from_slice(&buf[..foot * n]);
    buf.fill(0);
    let sample = &mut scratch[..n];
    for (x, s) in sample.iter_mut().enumerate() {
        *s = (((x as f32 + 0.5 - center as f32) / sx + center as f32).floor() as i32)
            .clamp(0, n as i32 - 1) as u32;
    }
    for y in 0..foot {
        let h = (foot - y) as f32 - 0.5;
        let src = foot as f32 - h / sy;
        if src < 0. {
            continue;
        }
        let offset = (p.sway * px as f32 * (h / body_h).min(1.)).round() as i32;
        for x in 0..n {
            let dx = x as i32 + offset;
            if dx < 0 || dx >= n as i32 {
                continue;
            }
            let c = src_pixels[src as usize * n + sample[x] as usize];
            if c >> 24 > 0 {
                buf[y * n + dx as usize] = c;
            }
        }
    }
    before_mitt(buf);
    if p.reach > 0.01 {
        // Reach in from the left temple when another face is just above.
        let offset = if covered {
            -6.8 + 1.3 * p.rub - (1. - p.reach)
        } else {
            2.9 * p.rub - 6. * (1. - p.reach)
        };
        let x = center as f32 + offset * px as f32;
        let y = contact + (1.35 - 9. * (1. - p.reach)) * px as f32;
        // Lift and shrink into the approach, keeping the palm tangent to the crown.
        let size =
            px as f32 * (if covered { 0.53 } else { 0.76 }) * smooth((p.reach * 2.6).min(1.));
        stamp_mitt(buf, n, size, x, y, 0.75 * p.rub + 1.8 * p.pressure);
    }
    if p.time > 0.35 && p.reach > 0.5 {
        let age = (p.time - 0.35) % 0.91 / 0.91;
        heart(
            buf,
            n,
            (53. + age * 4.) * unit,
            (25. - age * 14.) * unit,
            unit * (0.55 + 0.7 * (age * std::f32::consts::PI).sin()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn released_rub_is_continuous_and_rebounds() {
        let mut p = Pat::new(50., true);
        for _ in 0..30 {
            p.guide(0.9);
        }
        let before = p.pose(830.);
        p.release(830.);
        let after = p.pose(830.);
        assert_eq!(before.rub, after.rub);
        assert_eq!(before.pressure, after.pressure);
        assert!(!p.done(1200.) && p.done(1400.));
        assert!((0..51).any(|i| p.pose(830. + 10. * i as f64).pressure < 0.));
        assert_eq!(p.pose(p.deadline()).reach, 0.);
    }

    #[test]
    fn glove_is_one_palm_without_a_pincer() {
        // Each scan line through the mitt is connected, all the way to the cuff.
        for px in [3, 4, 5, 6, 8, 12] {
            let n = 34 * px;
            let mut buf = vec![0; (n * n) as usize];
            for drag in [true, false] {
                buf.fill(0);
                icon(&mut buf, px, drag);
                let mut rows = 0;
                for row in buf.chunks(n as usize) {
                    let Some(i) = row.iter().position(|&p| p != 0) else {
                        continue;
                    };
                    let j = row.iter().rposition(|&p| p != 0).unwrap();
                    assert!(row[i..=j].iter().all(|&c| c >> 24 == 255));
                    rows += 1;
                }
                assert!(rows >= 7 * px);
            }
        }
    }
}
