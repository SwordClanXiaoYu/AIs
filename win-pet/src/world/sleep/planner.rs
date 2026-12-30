// SPDX-License-Identifier: GPL-3.0-only
//! Explicit tray formations. Ambient naps never call this planner.
use super::*;

// At most six actors. Match the nearest available bed to each actor, giving
// priority to keeping a sleeper on the same level when new friends arrive.
fn assign(world: &World, group: &[usize], slots: &[Bed]) -> Option<Vec<usize>> {
    let full = (1usize << group.len()) - 1;
    let mut cost = [f32::INFINITY; 64];
    let mut pick = [0usize; 64];
    cost[0] = 0.;
    for mask in 0..full {
        let slot = slots[mask.count_ones() as usize];
        for (bit, &id) in group.iter().enumerate() {
            let next = mask | 1 << bit;
            if mask == next {
                continue;
            }
            let m = &world.mascots[id];
            let d = (slot.x - m.cx) / world.px as f32;
            let travel = match m.nap.filter(|n| n.resting(world.now_ms)) {
                Some(n) if n.bed.row == slot.row && (n.bed.x - slot.x).abs() < 0.01 => 0.,
                Some(_) => continue,
                None => d.abs() + 0.003 * d * d,
            };
            if cost[mask] + travel < cost[next] {
                cost[next] = cost[mask] + travel;
                pick[next] = bit;
            }
        }
    }
    if !cost[full].is_finite() {
        return None;
    }
    let mut mask = full;
    let mut order = Vec::with_capacity(slots.len());
    while mask != 0 {
        let bit = pick[mask];
        order.push(group[bit]);
        mask ^= 1 << bit;
    }
    order.reverse();
    Some(order)
}

impl World {
    /// Explicit tray commands reserve a formation, but arrival and departure
    /// are still individual. Natural naps never call this formation planner.
    pub fn sleep_group(&mut self, mode: usize, manual: bool) -> bool {
        if self.moving_to_bed() {
            return false;
        }
        let mut ids: Vec<_> = (0..self.mascots.len())
            .filter(|&i| self.ready_for_bed(i, manual))
            .collect();
        if ids.is_empty() {
            return false;
        }
        if mode == 6 || mode == 1 && ids.iter().any(|&i| self.sleeping(i)) {
            if let Some((i, b)) = self.joining_candidate(manual) {
                self.start_nap(i, b, 0., true);
                self.next_nap_check = self.now_ms + 6000.;
                return true;
            }
            return false;
        }
        if mode == 0 {
            ids.retain(|&i| self.mascots[i].nap.is_none());
            if ids.is_empty() {
                return false;
            }
            let start = self.rng.next_u64() as usize % ids.len();
            ids.rotate_left(start);
            let Some((id, b)) = ids.into_iter().find_map(|id| {
                self.floor_spot(id, self.mascots[id].cx, true)
                    .map(|b| (id, b))
            }) else {
                return false;
            };
            self.start_nap(id, b, 0., false);
            self.next_nap_check = self.now_ms + 5500.;
            return true;
        }
        ids.sort_by(|&a, &b| self.mascots[a].cx.total_cmp(&self.mascots[b].cx));
        // Explicit group requests only involve one local cluster. Existing
        // sleepers are anchors, never pieces to slide into a new formation.
        let clusters: Vec<_> = ids
            .chunk_by(|&a, &b| self.mascots[b].cx - self.mascots[a].cx <= 27. * self.px as f32)
            .collect();
        let want = match mode {
            1..=3 => mode + 1,
            _ => 1,
        };
        let Some(cluster) = clusters
            .iter()
            .copied()
            .filter(|c| c.len() >= want)
            .max_by_key(|c| (c.len(), c.iter().filter(|&&i| self.sleeping(i)).count()))
        else {
            return false;
        };
        let count = match mode {
            1..=3 => mode + 1,
            _ => cluster.len(),
        };
        let options: Vec<_> = cluster
            .windows(count)
            .filter(|g| g.iter().any(|&i| !self.sleeping(i)))
            .collect();
        if options.is_empty() {
            return false;
        }
        let group = options[self.rng.next_u64() as usize % options.len()];
        let rows: &[usize] = match (mode, count) {
            (4, _) => &[count],
            (_, 3) => &[2, 1],
            (_, 4) => &[3, 1],
            (_, 5) => &[3, 2],
            (_, 6) => &[3, 2, 1],
            _ => &[count],
        };
        let px = self.px as f32;
        let gap = if rows.len() > 1 { GAP } else { LEAN } * px;
        let radius = (rows[0] - 1) as f32 * gap / 2.;
        let lo = self.roam_edge() + radius;
        let hi = (self.work_w as f32 - 108. * self.scale() - radius).max(lo);
        let asleep: Vec<_> = group
            .iter()
            .copied()
            .filter(|&i| self.sleeping(i))
            .collect();
        let anchor = if asleep.is_empty() { group } else { &asleep };
        let mean = anchor.iter().map(|&i| self.mascots[i].cx).sum::<f32>() / anchor.len() as f32;
        let mut candidates = vec![mean.clamp(lo, hi), lo, hi];
        for &id in &asleep {
            let bed = self.bed(id).unwrap();
            if let Some(&num) = rows.get(bed.row as usize) {
                for i in 0..num {
                    candidates.push(bed.x - (i as f32 - (num - 1) as f32 / 2.) * gap);
                }
            }
        }
        for m in &self.mascots {
            if !group.contains(&m.id) {
                let x = self.bed(m.id).map_or(m.cx, |b| b.x);
                for d in [-1., 1.] {
                    candidates.push((x + d * (radius + 18. * px)).clamp(lo, hi));
                }
            }
        }
        let center = candidates
            .into_iter()
            .filter(|&x| {
                x >= lo - 0.01
                    && x <= hi + 0.01
                    && self.mascots.iter().all(|m| {
                        group.contains(&m.id)
                            || (self.bed(m.id).map_or(m.cx, |b| b.x) - x).abs() >= radius + 17. * px
                    })
                    && asleep.iter().all(|&i| {
                        let bed = self.bed(i).unwrap();
                        rows.get(bed.row as usize).is_some_and(|&num| {
                            (0..num).any(|col| {
                                (bed.x - x - (col as f32 - (num - 1) as f32 / 2.) * gap).abs()
                                    < 0.01
                            })
                        })
                    })
            })
            .min_by(|a, b| (a - mean).abs().total_cmp(&(b - mean).abs()));
        let Some(center) = center else {
            // An existing cuddle that cannot fit the preset stays intact.
            return !asleep.is_empty() && self.sleep_group(6, manual);
        };
        let mut slots = Vec::new();
        for (row, &num) in rows.iter().enumerate() {
            for col in 0..num {
                slots.push(Bed {
                    x: center + (col as f32 - (num - 1) as f32 / 2.) * gap,
                    row: row as u8,
                });
            }
        }
        let Some(group) = assign(self, group, &slots) else {
            return false;
        };
        let mut order: Vec<_> = (0..count).filter(|&k| !self.sleeping(group[k])).collect();
        order.sort_by(|&a, &b| {
            slots[a].row.cmp(&slots[b].row).then_with(|| {
                (slots[a].x - self.mascots[group[a]].cx)
                    .abs()
                    .total_cmp(&(slots[b].x - self.mascots[group[b]].cx).abs())
            })
        });
        if order
            .iter()
            .any(|&k| (self.mascots[group[k]].cx - slots[k].x).abs() > 58. * px)
        {
            return false;
        }
        let mut ready = 0.;
        for k in order {
            let id = group[k];
            self.start_nap(id, slots[k], ready, true);
            let n = self.mascots[id].nap.unwrap();
            ready = n.start + n.travel - self.now_ms + self.rng.range(570., 1850.) as f64;
        }
        self.settle_after_removal();
        self.next_nap_check = self.now_ms + ready + 4500.;
        true
    }
}
