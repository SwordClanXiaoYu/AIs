// SPDX-License-Identifier: GPL-3.0-only
// Based on Obsidian Prism, Copyright (C) 2026 RMvdesi. See NOTICE and THIRD_PARTY_NOTICES.md.
// Modified by AIs on 2026-12-26: Rust/Win32 adaptation and additional mascot support.
//! Player actions and local reactions. A prop may only affect its recipient and willing neighbours.
use super::{leisure, pat, Clip, Species, World};
use leisure::impact::{Reaction, PANCAKE_MS, REACTION_MS};

impl World {
    pub(super) fn step_action(&mut self, id: usize) {
        let m = &mut self.mascots[id];
        if m.override_pose != Some("hammer") || self.now_ms - m.clip_start_ms < REACTION_MS {
            return;
        }
        let Some(outcome) = m.last_hit else { return };
        // Keep the impact clock running through the long wobble. Changing
        // the expression must not reset its progress or wake a pet twice.
        m.override_pose = Some(outcome.pose());
        if outcome != Reaction::Pancake {
            m.clip_start_tick = self.tick;
            m.clip_start_ms = self.now_ms;
        }
    }
    pub fn random_food(&mut self) -> &'static str {
        leisure::FOOD[self.rng.next_u64() as usize % 5]
    }

    /// Stable riders and supports can receive a prop without leaving their stack.
    pub(crate) fn can_use_tool(&self, id: usize) -> bool {
        let m = &self.mascots[id];
        let root = &self.mascots[self.tower_root(id)];
        !m.dragging && !m.ballistic && !root.ballistic && !root.dragging
    }

    pub fn begin_pat(&mut self, id: usize, held: bool) -> bool {
        if !self.can_use_tool(id) {
            return false;
        }
        let asleep = self.mascots[id].nap.is_some_and(|n| n.resting(self.now_ms));
        if !asleep {
            self.wake_one(id);
            self.interrupt_social(id);
            self.postpone_sleep(id);
        }
        let m = &mut self.mascots[id];
        m.routine.reset_links();
        m.seq.clear();
        m.sym = None;
        m.override_pose = Some("hand");
        m.override_until_ms = if held {
            f64::INFINITY
        } else {
            self.now_ms + pat::AUTO_MS
        };
        m.clip_start_tick = self.tick;
        m.override_rot = 0.;
        m.mirror = false;
        m.clip_param = None;
        m.pat = Some(pat::Pat::new(self.now_ms, held));
        m.dirty_bitmap = true;
        true
    }
    pub fn guide_pat(&mut self, id: usize, x: f32) {
        if let Some(p) = &mut self.mascots[id].pat {
            p.guide(x)
        }
    }
    pub fn release_pat(&mut self, id: usize) {
        let m = &mut self.mascots[id];
        if let Some(p) = &mut m.pat {
            p.release(self.now_ms);
            m.override_until_ms = p.deadline();
        }
    }
    pub fn patting(&self, id: usize) -> bool {
        self.mascots[id].pat.is_some()
    }
    pub fn use_tool(&mut self, id: usize, prop: &'static str) {
        if !self.can_use_tool(id) {
            return;
        }
        self.defer_theater();
        self.postpone_sleep(id);
        self.mascots[id].seq.clear();
        self.mascots[id].sym = None;
        self.mascots[id].poke_count = 0;
        if prop == "hammer" {
            let hit = Reaction::pick(self.mascots[id].last_hit, self.rng.next_u64());
            self.mascots[id].last_hit = Some(hit);
            let length = if hit == Reaction::Pancake {
                PANCAKE_MS
            } else {
                REACTION_MS + self.rng.range(2100., 3600.) as f64
            };
            self.start_clip(id, Clip::new("hammer", length));
        } else if prop == "hand" {
            self.begin_pat(id, false);
        } else {
            self.start_clip(id, Clip::new(prop, 3200.));
            if self.is_free_ground(id) && !self.has_rider(id) && self.rng.f32() < 0.44 {
                self.share_with_neighbour(id, prop);
            }
        }
    }

    pub fn trigger_poke(&mut self, id: usize) {
        let now = self.now_ms;
        let woke = self.mascots[id].woke_on_down || self.sleeping(id);
        self.postpone_sleep(id);
        self.mascots[id].woke_on_down = false;
        if woke {
            self.mascots[id].awake_until_ms = now + 20_000.0;
        }
        self.defer_theater();
        if woke {
            self.mascots[id].poke_count = 0;
            self.mascots[id].last_poke_ms = now;
            self.start_clip(id, Clip::new("sulk", 1100.0).symbol("vein").mirrored());
            return;
        }
        if now - self.mascots[id].last_poke_ms > 4500.0 {
            self.mascots[id].poke_count = 0;
        }
        self.mascots[id].poke_count += 1;
        self.mascots[id].last_poke_ms = now;
        let in_tower = self.tower_members(id).len() >= 2;
        let count = self.mascots[id].poke_count;
        match count {
            1 => {
                let sp = self.mascots[id].species;
                let r = self.rng.f32();
                let pose = if sp == Species::Cat && r < 0.45 {
                    "groom"
                } else if sp == Species::Dragon && r < 0.55 {
                    "dragonFlame"
                } else if sp == Species::Whale && r < 0.55 {
                    "whaleSpout"
                } else {
                    "happy"
                };
                let dur = if pose == "dragonFlame" || pose == "whaleSpout" {
                    1400.0
                } else {
                    750.0
                };
                self.start_clip(id, Clip::new(pose, dur).symbol("spark"));
                if !in_tower {
                    self.launch_ballistic(id, 0.0, -4.4 * self.scale());
                }
            }
            2 => {
                self.reset_motion(id, true, true);
                self.start_clip(id, Clip::new("jiggle", 950.0).symbol("note"));
            }
            3 => {
                self.reset_motion(id, true, true);
                self.start_clip(id, Clip::new("tilt", 1100.0).symbol("q").tilt(-9.0));
            }
            4 => {
                self.start_clip(id, Clip::new("wow", 950.0).symbol("bang"));
                if !in_tower {
                    self.launch_ballistic(id, 0.0, -3.2 * self.scale());
                }
            }
            _ => {
                self.mascots[id].poke_count = 0;
                self.start_clip(id, Clip::new("sulk", 3200.0).symbol("vein").mirrored());
            }
        }
    }
}
