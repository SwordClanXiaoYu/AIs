//! Secondary line on the right-click HUD. No hover window or cursor polling.
use super::World;

pub fn caption(w: &World, key: usize) -> String {
    let Some(i) = w.mascots.iter().position(|m| m.species as usize == key) else {
        return String::new();
    };
    let activity = w.idle_caption(i);
    if key == 5 {
        return activity.into();
    }
    let stats = w.snapshot.stats[key];
    if stats.direct && stats.valid {
        format!("今日  ·  {} Token", stats.input + stats.output)
    } else if stats.valid {
        format!(
            "今日 {} 次  ·  {} Token",
            stats.requests,
            stats.input + stats.output
        )
    } else {
        activity.into()
    }
}

#[test]
fn compact_caption() {
    let mut w = World::new(0, 0, 1920, 1080, 3, 12);
    w.snapshot.connected = true;
    w.snapshot.stats[4].valid = true;
    w.snapshot.stats[4].requests = 17;
    assert!(caption(&w, 4).contains("17 次"));
    assert!(!caption(&w, 5).contains("Token"));
}
