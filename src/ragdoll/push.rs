//! Pushing ragdolls (`docs/PHASE3.md`): a body moving into a ragdoll adds at most 0.12 plus
//! 0.22 x its closing speed to the points it overlaps, capped at 0.20 a tick; ragdolls lying
//! against each other are eased apart. The entity under a ragdoll is pushed by vanilla as
//! always; this is how its limbs give way. Each side pushes its own copy (the clients theirs,
//! the server its copy of a downed player's).

use super::verlet::Body;
use crate::math::*;
use mod_api::{EntityRef, Host, LevelRef};
use std::collections::HashSet;

pub const BASE: f64 = 0.12;
pub const PER_SPEED: f64 = 0.22;
pub const CAP: f64 = 0.20;

/// A body that can push: its box and its velocity (blocks a tick).
#[derive(Clone, Copy, Debug)]
pub struct Pusher {
    pub lo: V3,
    pub hi: V3,
    pub vel: V3,
}

/// Push a body's points out of the boxes moving into them, sideways from each box's middle.
/// A point already moving away at least as fast keeps its own speed.
pub fn push(body: &mut Body, pushers: &[Pusher]) {
    for b in pushers {
        let centre = scale(add(b.lo, b.hi), 0.5);
        let half = ((b.hi[0] - b.lo[0]).max(b.hi[2] - b.lo[2]) * 0.5).max(0.05);
        for i in 0..body.points.len() {
            let pt = body.points[i];
            let r = pt.radius;
            let inside = (0..3).all(|k| pt.pos[k] >= b.lo[k] - r && pt.pos[k] <= b.hi[k] + r);
            if !inside {
                continue;
            }
            let away = [pt.pos[0] - centre[0], 0.0, pt.pos[2] - centre[2]];
            let dir = if len(away) > 1e-4 {
                norm(away)
            } else if len([b.vel[0], 0.0, b.vel[2]]) > 1e-4 {
                norm([b.vel[0], 0.0, b.vel[2]])
            } else {
                [1.0, 0.0, 0.0]
            };
            // Deeper in, harder; at the box's edge, barely.
            let depth = ((half + r - len(away)) / (half + r)).clamp(0.0, 1.0);
            let closing = dot(sub(b.vel, pt.velocity()), dir).max(0.0);
            let want = (BASE * depth + PER_SPEED * closing).min(CAP);
            let has = dot(pt.velocity(), dir);
            if want > has {
                body.push(i, scale(dir, want - has.max(0.0)));
            }
        }
    }
}

/// Ease a body's points out of another body's (`others`: centre and radius), half the overlap
/// each tick (the other body does the same from its side), at most 0.1.
pub fn separate(body: &mut Body, others: &[(V3, f64)]) {
    for p in &mut body.points {
        for &(o, or) in others {
            let d = sub(p.pos, o);
            let dist = len(d);
            let reach = p.radius + or;
            if dist >= reach {
                continue;
            }
            let dir = if dist > 1e-6 { scale(d, 1.0 / dist) } else { [0.0, 1.0, 0.0] };
            let m = ((reach - dist) * 0.5).min(0.1);
            p.pos = add(p.pos, scale(dir, m));
        }
    }
}

/// Whether an entity kind can push a body (no items, orbs or projectiles).
pub fn can_push(kind: &str) -> bool {
    let path = kind.split_once(':').map_or(kind, |(_, p)| p);
    !(path.contains("arrow")
        || path.contains("item")
        || path.contains("experience")
        || path.contains("potion")
        || path.contains("pearl")
        || path.contains("snowball")
        || path.ends_with("egg")
        || path.contains("fireball")
        || path.contains("trident")
        || path.contains("falling_block")
        || path.contains("display")
        || path == "marker"
        || path == "area_effect_cloud"
        || path == "lightning_bolt")
}

/// The bodies near `centre` that push, leaving out the ragdoll's own entity and `skip` (other
/// ragdolls' entities, corpse shells).
pub fn pushers(host: &dyn Host, level: LevelRef, centre: V3, own: u32, skip: &HashSet<u32>) -> Vec<Pusher> {
    let r = 1.8;
    let Some(near) = level.entities_in(host, sub(centre, [r; 3]), add(centre, [r; 3])) else { return Vec::new() };
    near.into_iter()
        .filter(|e: &EntityRef| e.id() != own && !skip.contains(&e.id()))
        .filter(|e| e.kind(host).is_some_and(|k| can_push(&k.id(host))))
        .filter_map(|e| {
            let b = e.bounding_box(host)?;
            Some(Pusher { lo: b[0], hi: b[1], vel: e.velocity(host).unwrap_or([0.0; 3]) })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::rig;
    use super::*;

    fn lying() -> Body {
        // A body flat on its back along z, at rest.
        let mut b = rig::humanoid([0.0, 0.0, 0.0], 0.0, 1.0);
        for p in &mut b.points {
            p.pos = [p.pos[0], 0.15, -p.pos[1]];
            p.prev = p.pos;
        }
        b
    }

    #[test]
    fn walking_into_a_body_pushes_its_limbs_aside() {
        let mut b = lying();
        // A player walking east (+x) at 0.2 a tick, standing over the body's left side.
        let p = Pusher { lo: [-0.1, 0.0, -1.2], hi: [0.5, 1.8, -0.6], vel: [0.2, 0.0, 0.0] };
        push(&mut b, &[p]);
        let moved: Vec<V3> = b.points.iter().map(|q| q.velocity()).filter(|v| len(*v) > 1e-9).collect();
        assert!(!moved.is_empty());
        assert!(moved.iter().all(|v| len(*v) <= CAP + 1e-9), "{moved:?}");
        // A second push the same tick adds nothing past the cap.
        push(&mut b, &[p]);
        assert!(b.points.iter().all(|q| len(q.velocity()) <= CAP + 1e-9));
    }

    #[test]
    fn a_body_out_of_reach_is_untouched() {
        let mut b = lying();
        push(&mut b, &[Pusher { lo: [3.0, 0.0, 3.0], hi: [3.6, 1.8, 3.6], vel: [-0.3, 0.0, 0.0] }]);
        assert!(b.points.iter().all(|q| len(q.velocity()) < 1e-12));
    }

    #[test]
    fn overlapping_bodies_ease_apart() {
        let mut b = lying();
        let head = b.points[rig::HEAD].pos;
        separate(&mut b, &[(add(head, [0.05, 0.0, 0.0]), 0.2)]);
        assert!(b.points[rig::HEAD].pos[0] < head[0]);
    }

    #[test]
    fn only_bodies_push() {
        assert!(can_push("minecraft:player") && can_push("minecraft:zombie") && can_push("minecraft:cow"));
        assert!(!can_push("minecraft:item") && !can_push("minecraft:arrow") && !can_push("minecraft:experience_orb"));
    }
}
