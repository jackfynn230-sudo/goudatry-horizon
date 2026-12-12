//! Being down (`docs/PHASE3.md`): a medical knockout or a combat knockdown, how they stack, the
//! momentum gate on the rise, the 14-tick get-up and the 4-key WASD escape. Pure rules over game
//! ticks; `server.rs` feeds them the world.

use crate::math::Rng;

/// Ticks a concussion keeps you out.
pub const CONCUSSION: i64 = 160;
/// Ticks a poise-break knockdown keeps a player or a mob down.
pub const POISE_KNOCKDOWN: i64 = 30;
/// Ticks standing back up takes.
pub const GET_UP: i64 = 14;
/// Speed (blocks a tick) a hit must leave a body moving at to launch it.
pub const LAUNCH_SPEED: f64 = 1.15;
/// Escape keys in a sequence.
pub const ESCAPE_KEYS: usize = 4;
/// Ticks a mob lies ready to rise but pinned (no room to stand) before it crawls out.
pub const CRAWL_AFTER: i64 = 40;
/// Ticks a wrong key locks the escape.
const WRONG_LOCK: i64 = 3;

/// A launched body stays down a little longer the faster it flew.
pub fn launch_ticks(speed: f64) -> i64 {
    (9 + (speed.min(5.5) * 3.0).ceil() as i64).clamp(10, 26)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Concussion or fainting: the screen goes dark.
    Medical,
    /// Knocked flat by a hit: awake.
    Knockdown,
}

/// The escape sequence: four of W, A, S, D (0..4), never the same twice running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Escape {
    pub keys: [u8; ESCAPE_KEYS],
    pub step: u8,
    /// No key counts before this tick (a wrong key's lock, or the tick after a right one).
    pub ready: i64,
}

impl Escape {
    pub fn new(rng: &mut Rng, now: i64) -> Escape {
        let mut keys = [0u8; ESCAPE_KEYS];
        let mut last = u8::MAX;
        for k in &mut keys {
            let mut key = (rng.f() * 4.0) as u8 % 4;
            if key == last {
                key = (key + 1 + (rng.f() * 3.0) as u8 % 3) % 4;
            }
            *k = key;
            last = key;
        }
        Escape { keys, step: 0, ready: now }
    }
    /// The key to press now.
    pub fn next(&self) -> u8 {
        self.keys[usize::from(self.step).min(ESCAPE_KEYS - 1)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Too soon after the last key: ignored.
    Ignored,
    Right,
    /// Wrong: a fresh sequence, locked for a moment.
    Wrong,
    /// The last key: up now.
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Down {
    pub kind: Kind,
    pub since: i64,
    /// The timer's end.
    pub wake_at: i64,
    /// The momentum gate: no rise before this (contacts and movement push it on).
    pub gate: i64,
    last_contact: i64,
    /// Since when it has been ready to rise with no room to stand.
    pinned_since: Option<i64>,
    /// When the get-up began, while it runs.
    pub rising: Option<i64>,
    pub escape: Escape,
}

/// What a tick did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Down,
    /// The get-up began this tick.
    Rising,
    /// No room overhead mid-rise: back down.
    Fell,
    /// Partway up.
    StillRising,
    /// Standing: the state ends.
    Up,
}

impl Down {
    pub fn new(kind: Kind, now: i64, ticks: i64, rng: &mut Rng) -> Down {
        Down { kind, since: now, wake_at: now + ticks, gate: now, last_contact: i64::MIN / 2, pinned_since: None, rising: None, escape: Escape::new(rng, now) }
    }

    /// Another knock while already down: a medical knockout turns a knockdown medical (waking at
    /// the later time) and is ignored on a medical one; a knockdown puts a rising body back down
    /// and extends the timer.
    pub fn knock(&mut self, kind: Kind, now: i64, ticks: i64) {
        match (self.kind, kind) {
            (Kind::Medical, Kind::Medical) => {}
            (Kind::Knockdown, Kind::Medical) => {
                self.kind = Kind::Medical;
                self.wake_at = self.wake_at.max(now + ticks);
            }
            (_, Kind::Knockdown) => {
                self.wake_at = self.wake_at.max(now + ticks);
                self.rising = None;
            }
        }
    }

    /// One tick. `moving`: the body still moves; `contact`: it hit terrain this tick;
    /// `can_stand`: a standing box fits where it lies.
    pub fn tick(&mut self, now: i64, moving: bool, contact: bool, can_stand: bool) -> Step {
        if moving {
            self.gate = self.gate.max(now + 4);
        }
        if contact && now - self.last_contact >= 5 {
            self.gate = self.gate.max(now + 7);
            self.last_contact = now;
        }
        match self.rising {
            Some(start) => {
                if !can_stand {
                    self.rising = None;
                    Step::Fell
                } else if now - start >= GET_UP {
                    Step::Up
                } else {
                    Step::StillRising
                }
            }
            None => {
                let ready = now >= self.wake_at && now >= self.gate;
                if ready && !can_stand {
                    self.pinned_since.get_or_insert(now);
                } else {
                    self.pinned_since = None;
                }
                if ready && can_stand {
                    self.rising = Some(now);
                    Step::Rising
                } else {
                    Step::Down
                }
            }
        }
    }

    /// Ready to rise but pinned for `CRAWL_AFTER` ticks: a mob crawls out (`server.rs`).
    pub fn pinned(&self, now: i64) -> bool {
        self.pinned_since.is_some_and(|s| now - s >= CRAWL_AFTER)
    }

    /// Crawled out: the wait starts again.
    pub fn unpin(&mut self) {
        self.pinned_since = None;
    }

    /// 0 lying .. 1 standing, through the get-up.
    pub fn rise(&self, now: f64) -> f64 {
        self.rising.map_or(0.0, |s| ((now - s as f64) / GET_UP as f64).clamp(0.0, 1.0))
    }

    /// An escape key (0 W, 1 A, 2 S, 3 D).
    pub fn press(&mut self, key: u8, now: i64, rng: &mut Rng) -> Press {
        if now < self.escape.ready {
            return Press::Ignored;
        }
        if key != self.escape.next() {
            self.escape = Escape::new(rng, now + WRONG_LOCK);
            return Press::Wrong;
        }
        self.escape.step += 1;
        self.escape.ready = now + 1;
        if usize::from(self.escape.step) >= ESCAPE_KEYS { Press::Done } else { Press::Right }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng() -> Rng {
        Rng::new(7)
    }

    #[test]
    fn launch_times_follow_the_speed() {
        assert_eq!(launch_ticks(1.2), 13);
        assert_eq!(launch_ticks(0.1), 10);
        assert_eq!(launch_ticks(9.0), 26);
    }

    #[test]
    fn escape_sequences_never_repeat_a_key_twice_running() {
        let mut r = rng();
        for i in 0..200 {
            let e = Escape::new(&mut r, i);
            assert!(e.keys.iter().all(|&k| k < 4));
            assert!(e.keys.windows(2).all(|w| w[0] != w[1]), "{:?}", e.keys);
        }
    }

    #[test]
    fn the_right_four_keys_wake_you_and_a_wrong_one_restarts() {
        let mut r = rng();
        let mut d = Down::new(Kind::Medical, 0, CONCUSSION, &mut r);
        let keys = d.escape.keys;
        assert_eq!(d.press(keys[0], 0, &mut r), Press::Right);
        assert_eq!(d.press(keys[1], 0, &mut r), Press::Ignored, "one tick between keys");
        assert_eq!(d.press(keys[1], 1, &mut r), Press::Right);
        let wrong = (keys[2] + 1) % 4;
        assert_eq!(d.press(wrong, 2, &mut r), Press::Wrong);
        assert_eq!(d.escape.step, 0);
        assert_eq!(d.press(d.escape.next(), 3, &mut r), Press::Ignored, "locked after a wrong key");
        let mut t = 5;
        let mut last = Press::Ignored;
        for _ in 0..ESCAPE_KEYS {
            last = d.press(d.escape.next(), t, &mut r);
            t += 1;
        }
        assert_eq!(last, Press::Done);
    }

    #[test]
    fn knocks_stack_as_the_java_did() {
        let mut r = rng();
        let mut d = Down::new(Kind::Medical, 0, 100, &mut r);
        d.knock(Kind::Medical, 50, 160);
        assert_eq!(d.wake_at, 100, "a second knockout doesn't extend the first");
        let mut k = Down::new(Kind::Knockdown, 0, 30, &mut r);
        k.knock(Kind::Medical, 10, 160);
        assert_eq!((k.kind, k.wake_at), (Kind::Medical, 170));
        let mut g = Down::new(Kind::Knockdown, 0, 10, &mut r);
        assert_eq!(g.tick(10, false, false, true), Step::Rising);
        g.knock(Kind::Knockdown, 12, 30);
        assert_eq!((g.rising, g.wake_at), (None, 42), "knocked down again mid-rise");
    }

    #[test]
    fn the_rise_waits_for_the_timer_the_gate_and_headroom() {
        let mut r = rng();
        let mut d = Down::new(Kind::Knockdown, 0, 10, &mut r);
        assert_eq!(d.tick(5, true, false, true), Step::Down);
        // Still sliding at 10: the gate holds it to 4 ticks after it stops.
        assert_eq!(d.tick(10, true, false, true), Step::Down);
        assert_eq!(d.tick(12, false, false, true), Step::Down);
        assert_eq!(d.tick(14, false, false, false), Step::Down, "no room to stand");
        assert_eq!(d.tick(15, false, false, true), Step::Rising);
        assert_eq!(d.tick(20, false, false, true), Step::StillRising);
        assert!((d.rise(22.0) - 0.5).abs() < 1e-9);
        assert_eq!(d.tick(22, false, false, false), Step::Fell);
        assert_eq!(d.tick(23, false, false, true), Step::Rising);
        assert_eq!(d.tick(37, false, false, true), Step::Up);
    }

    #[test]
    fn a_mob_pinned_without_headroom_crawls_after_forty_ticks() {
        let mut r = rng();
        let mut d = Down::new(Kind::Knockdown, 0, 10, &mut r);
        for t in 0..10 {
            d.tick(t, false, false, false);
        }
        assert!(!d.pinned(10), "not ready yet");
        for t in 10..49 {
            d.tick(t, false, false, false);
        }
        assert!(!d.pinned(49));
        d.tick(50, false, false, false);
        assert!(d.pinned(50));
        d.unpin();
        assert!(!d.pinned(50));
        // Room again: no longer pinned, and it rises.
        assert_eq!(d.tick(51, false, false, true), Step::Rising);
        assert!(!d.pinned(200));
    }
}
