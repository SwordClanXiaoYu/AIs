// SPDX-License-Identifier: GPL-3.0-only
//! A single entry point for timed gestures. Callers supply only the modifiers
//! that matter. Sleep and held input keep their own independent lifetimes.
use super::World;

pub(super) struct Clip {
    pose: &'static str,
    dur_ms: f64,
    sym: Option<&'static str>,
    dir_left: Option<bool>,
    mirror: bool,
    rot: f32,
    patrol_dir: Option<f32>,
}
impl Clip {
    pub(super) fn new(pose: &'static str, dur_ms: f64) -> Self {
        Self {
            pose,
            dur_ms,
            sym: None,
            dir_left: None,
            mirror: false,
            rot: 0.,
            patrol_dir: None,
        }
    }
    pub(super) fn symbol(mut self, s: &'static str) -> Self {
        self.sym = Some(s);
        self
    }
    pub(super) fn facing_left(mut self, left: bool) -> Self {
        self.dir_left = Some(left);
        self
    }
    pub(super) fn mirrored(mut self) -> Self {
        self.mirror = true;
        self
    }
    pub(super) fn tilt(mut self, degrees: f32) -> Self {
        self.rot = degrees;
        self
    }
    pub(super) fn patrol(mut self, direction: f32) -> Self {
        self.patrol_dir = Some(direction);
        self
    }
}
impl World {
    pub(super) fn start_clip(&mut self, id: usize, clip: Clip) {
        let Clip {
            pose,
            dur_ms,
            sym,
            dir_left,
            mirror,
            rot,
            patrol_dir,
        } = clip;
        let now = self.now_ms;
        self.wake_one(id);
        self.interrupt_social(id);
        let m = &mut self.mascots[id];
        m.sym = None;
        m.routine.reset_links();
        m.pat = None;
        m.override_pose = Some(pose);
        m.override_until_ms = now + dur_ms;
        m.override_rot = rot;
        m.mirror = mirror;
        if let Some(dl) = dir_left {
            m.dir_left = dl;
        }
        m.clip_start_tick = self.tick;
        m.clip_start_ms = now;
        m.clip_param = if matches!(pose, "book" | "paper" | "sketch") {
            Some((self.rng.next_u64() % 9) as i32)
        } else {
            None
        };
        if let Some(s) = sym {
            m.sym = Some(s);
            m.sym_until_ms = now + dur_ms;
        }
        if let Some(pd) = patrol_dir {
            m.patrol_dir = pd;
            m.dir_left = pd < 0.0;
        }
    }
}
