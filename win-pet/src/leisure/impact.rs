// SPDX-License-Identifier: GPL-3.0-only
//! The mallet, silhouette, face and stack all use one clock starting at release.
//! Distances are measured from the feet, so a hit never moves the floor.

pub const CONTACT_MS: f32 = 240.;
pub const RETRACT_MS: f32 = 520.;
pub const REACTION_MS: f64 = 760.;
pub const PANCAKE_MS: f64 = 2220.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reaction {
    Dizzy,
    Temper,
    Pancake,
}
impl Reaction {
    pub fn pick(previous: Option<Self>, random: u64) -> Self {
        let choices = [Self::Dizzy, Self::Temper, Self::Pancake];
        let index = match previous {
            Some(old) => (old as usize + 1 + (random as usize & 1)) % 3,
            None => (random % 3) as usize,
        };
        choices[index]
    }

    pub fn pose(self) -> &'static str {
        match self {
            Self::Dizzy => "dizzy",
            Self::Temper => "temper",
            Self::Pancake => "pancake",
        }
    }
}

pub(super) fn smooth(t: f32) -> f32 {
    let u = t.clamp(0., 1.);
    u * u * (3. - 2. * u)
}

/// Compression is signed. Negative values extend the body beyond its resting
/// height. Separate phase lags let the centre spring back before the edges.
#[derive(Clone, Copy)]
pub struct Impact {
    age: f32,
    release: f32,
    long: bool,
    hold: f32,
    swell: f32,
    ripple: f32,
    lean: f32,
}

impl Impact {
    pub fn sample(elapsed_ms: f32, long: bool) -> Self {
        let age = elapsed_ms - CONTACT_MS;
        let release = if long { 970. } else { 72. };
        // Step at contact, a little follow-through and a small preparatory
        // squeeze just before the longer spring lets go.
        let hold = if long {
            0.54 + 0.064 * smooth(age / 34.) - 0.095 * smooth((age - 35.) / 170.)
                + 0.095 * smooth((age - release + 140.) / 140.)
        } else {
            0.51 + 0.055 * smooth(age / 38.)
        };
        let life = 1. - smooth((age - release - 155.) / if long { 460. } else { 208. });
        let swell = 0.083 * (-age.max(0.) / 260.).exp() * life;
        let ripple = if long { 0.064 } else { 0.035 } * smooth(age / 120.) * life;
        let lean = if long { 0.82 } else { 0.36 } * (age * 0.016).sin() * smooth(age / 65.) * life;
        Self {
            age,
            release,
            long,
            hold,
            swell,
            ripple,
            lean,
        }
    }

    fn compression(self, delay: f32) -> f32 {
        if self.age < 0. {
            return 0.;
        }
        let t = (self.age - self.release - delay).max(0.);
        if t == 0. {
            return self.hold;
        }
        let long = self.long;
        let frequency = if long { 0.0195 } else { 0.029 };
        let damping = if long { 0.0068 } else { 0.011 };
        let (s, c) = (frequency * t).sin_cos();
        let fade =
            1. - smooth((t - if long { 640. } else { 320. }) / if long { 208. } else { 90. });
        self.hold * (-damping * t).exp() * (c + damping / frequency * s) * fade
    }

    fn height_scale(self, x: f32) -> f32 {
        if self.age < 0. {
            return 1.;
        }
        let edge = x.abs().min(1.);
        let lag = smooth(edge) * if self.long { 36. } else { 19. };
        let wave = self.swell * (self.age * 0.031 - edge * 5.9).sin()
            + self.ripple * (self.age * 0.016 - x * 4.3).sin();
        // Every logical source row must keep at least one physical pixel
        // even at the minimum scale. In particular, never lose an eye.
        (1. - self.compression(lag) - wave).clamp(0.365, 1.26)
    }

    pub fn eyes(self) -> Option<&'static str> {
        if self.age < 0. {
            return None;
        }
        if self.age < 170. || (self.release - 98. ..self.release + 95.).contains(&self.age) {
            Some("closed")
        } else if self.age < 270. || (self.release + 95. ..self.release + 165.).contains(&self.age)
        {
            Some("half")
        } else {
            None
        }
    }

    /// Sample the composed sprite and its eyes together with nearest-neighbour
    /// lookup. Reuse the canvas scratch space. The shadow stays in place.
    pub fn deform(self, buf: &mut [u32], tmp: &mut [u32], px: i32) {
        if self.age < 0. || self.age > self.release + 900. {
            return;
        }
        let p = px as usize;
        let n = 34 * p;
        let foot = 30 * p;
        let mid = 17. * px as f32;
        let start = 12 * p;
        tmp[start * n..foot * n].copy_from_slice(&buf[start * n..foot * n]);
        let squeeze = self.compression(12.);
        let width = 1. + 0.70 * squeeze;
        // Share a height within each half-cell. Limit the change across a
        // one-pixel stem so the sprout and horn tips stay attached on release.
        let mut inv_y = [0.; 68];
        let mut previous = self.height_scale(-17. / (8. * width));
        for (i, inv) in inv_y.iter_mut().enumerate() {
            let local = ((i as f32 + 0.5) * 0.5 - 17.) / (8. * width);
            let scale = self
                .height_scale(local)
                .clamp(previous - 0.024, previous + 0.024);
            *inv = scale.recip();
            previous = scale;
        }
        for y in start..foot {
            let h = (foot - y) as f32 - 0.5;
            let v = (h / (9. * px as f32)).min(1.);
            let inv_x = (width + 0.08 * squeeze * (1. - 2. * v)).recip();
            let shear = self.lean * px as f32 * v;
            let row = &mut buf[y * n..(y + 1) * n];
            for (x, c) in row.iter_mut().enumerate() {
                let source_y = foot as f32 - h * inv_y[x * 2 / p];
                let source_x = mid + (x as f32 + 0.5 - mid - shear) * inv_x;
                *c = if source_y >= start as f32 && (0. ..n as f32).contains(&source_x) {
                    tmp[source_y as usize * n + source_x as usize]
                } else {
                    0
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contact_is_instant_and_both_springs_settle() {
        for long in [false, true] {
            let height = |age: f32| Impact::sample(CONTACT_MS + age, long).height_scale(0.);
            assert_eq!(height(-0.1), 1.);
            assert!(height(0.) < 0.50);
            let release = if long { 970. } else { 72. };
            let period = if long { 320. } else { 216. };
            let peaks: Vec<_> = (1..=3)
                .map(|n| height(release + period * 0.5 * n as f32) - 1.)
                .collect();
            assert!(
                peaks[0] > 0.1 && peaks[1] < 0. && peaks[2] > 0.,
                "{peaks:?}"
            );
            assert!(peaks[0] > -peaks[1] && -peaks[1] > peaks[2]);
            assert_eq!(height(release + 900.), 1.);
        }
    }

    #[test]
    fn one_cell_eyes_survive_and_the_floor_never_moves() {
        for p in [3, 4, 5, 8] {
            let n = 34 * p;
            let mut src = vec![0; n * n];
            let floor = 30 * p * n;
            src[floor..floor + n].fill(0x8000_0000);
            let eyes = [(14, 0xff11_2233), (19, 0xff33_2211)];
            for (x, ink) in eyes {
                for y in 24 * p..25 * p {
                    let i = y * n + x * p;
                    src[i..i + p].fill(ink);
                }
            }
            let mut buf = src.clone();
            let mut tmp = vec![0; n * n];
            for long in [false, true] {
                for t in (224..=2224).step_by(16) {
                    buf.copy_from_slice(&src);
                    Impact::sample(t as f32, long).deform(&mut buf, &mut tmp, p as i32);
                    for (_, ink) in eyes {
                        assert!(
                            buf.contains(&ink),
                            "lost eye {ink:x} at {t}ms, px={p}, long={long}"
                        );
                    }
                    assert_eq!(&buf[floor..], &src[floor..]);
                    if t == 224 || t == 2224 {
                        assert!(buf == src, "residual motion at {t}ms, px={p}, long={long}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_flat_pose_moves_and_the_centre_leads_recovery() {
        let diff = |time| {
            let p = Impact::sample(time, true);
            p.height_scale(-0.4) - p.height_scale(0.4)
        };
        let mut moving_left = false;
        let mut moving_right = false;
        for t in (560..1060).step_by(20) {
            let d = diff(t as f32);
            moving_left |= d > 0.06;
            moving_right |= d < -0.06;
        }
        assert!(moving_left && moving_right);
        let p = Impact::sample(1300., true);
        assert!(p.height_scale(0.) > p.height_scale(0.9) + 0.1);
    }
}
