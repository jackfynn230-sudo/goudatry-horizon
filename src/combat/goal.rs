//! The mob goals. The zombie family's `Attack` picks a move when its target is in range and holds
//! the MOVE and LOOK locks through wind-up, strike and recovery (and through a stagger), above
//! vanilla's melee goal. Other hostiles get `Staggered`, which only holds them still while their
//! poise is broken. The goals decide; `server::tick` sweeps the arcs and writes to the world.

use super::moves::{self, Family, MoveId};
use super::server;
use crate::math::*;
use mod_api::{EntityPart, Goal, GoalContext, GoalFlags, GoalRegistrar, Hand, RandomSource};

/// Above every vanilla goal of these mobs (a drowned's go-to-water goal is 1).
const PRIORITY: i32 = 0;

pub struct ZombieGoals;

#[mod_api::horizon_part]
impl EntityPart for ZombieGoals {
    fn register_goals(&self, goals: &mut GoalRegistrar<'_>) {
        let kind = goals.mob().id().to_string();
        if let Some(family) = Family::of(&kind) {
            goals.add_goal(PRIORITY, Attack { family, kind });
        }
    }
}

pub struct StaggerGoals;

#[mod_api::horizon_part]
impl EntityPart for StaggerGoals {
    fn register_goals(&self, goals: &mut GoalRegistrar<'_>) {
        let kind = goals.mob().id().to_string();
        goals.add_goal(PRIORITY, Staggered { kind });
    }
}

fn game_time(cx: &GoalContext<'_>) -> i64 {
    let host = cx.host();
    cx.mob().entity().level(host).and_then(|l| l.game_time(host)).unwrap_or_else(|| server::combat().now + 1)
}

pub struct Attack {
    family: Family,
    kind: String,
}

impl Attack {
    fn target_at(cx: &GoalContext<'_>) -> Option<(u32, V3, V3)> {
        let host = cx.host();
        let target = cx.mob().target(host)?;
        let e = target.entity();
        let pos = e.position(host)?;
        let eye = e.eye_position(host).unwrap_or(add(pos, [0.0, 1.6, 0.0]));
        Some((e.id(), pos, eye))
    }
}

impl Goal for Attack {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE.union(GoalFlags::LOOK)
    }
    fn name(&self) -> &'static str {
        "GoudaTryCombatAttack"
    }
    fn requires_update_every_tick(&self) -> bool {
        true
    }
    fn is_interruptable(&self) -> bool {
        false
    }

    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        let id = cx.mob().entity().id();
        let now = game_time(cx);
        let view = server::goal_view(id, &self.kind, now);
        if view.active.is_some() {
            return true;
        }
        if !view.ready {
            return false;
        }
        let host = cx.host();
        let Some(pos) = cx.mob().entity().position(host) else { return false };
        let Some((target, tpos, _)) = Self::target_at(cx) else { return false };
        let dist = ((tpos[0] - pos[0]).powi(2) + (tpos[2] - pos[2]).powi(2)).sqrt();
        if dist > 5.5 || (tpos[1] - pos[1]).abs() > 2.5 {
            return false;
        }
        let living = host.living(cx.mob().entity());
        let trident = living
            .and_then(|l| l.hand_item(host, Hand::Main))
            .is_some_and(|st| st.count() > 0 && st.item().id(host) == "minecraft:trident");
        let baby = living.and_then(|l| l.baby(host)).unwrap_or(false);
        let wet = cx.mob().entity().is_in_water(host).unwrap_or(false);
        let roll = cx.random().next_float();
        let Some(mv) = moves::choose(self.family, dist, roll, view.grab_ready, trident) else {
            // Nothing from here: think again in half a second.
            server::goal_wait(id, now + 10);
            return false;
        };
        let mut stretch = self.family.slowness();
        if self.family == Family::Drowned && wet {
            stretch *= 0.8;
        }
        if baby {
            stretch *= 0.75;
        }
        server::goal_start(id, mv, now, server::yaw_to(pos, tpos), target, stretch);
        true
    }

    fn can_continue(&mut self, cx: &mut GoalContext<'_>) -> bool {
        let id = cx.mob().entity().id();
        let now = game_time(cx);
        server::goal_view(id, &self.kind, now).active.is_some()
    }

    fn start(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
    }

    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        let id = cx.mob().entity().id();
        let now = game_time(cx);
        let Some((mv, t, facing)) = server::goal_view(id, &self.kind, now).active else { return };
        cx.stop_navigation();
        let host = cx.host();
        let Some(pos) = cx.mob().entity().position(host) else { return };
        let m = moves::get(mv);
        // Track the target through most of the wind-up, then commit.
        let tracking = !matches!(mv, MoveId::Stagger | MoveId::Hold) && t < m.strike_at() - 3.0;
        if tracking {
            if let Some((_, tpos, teye)) = Self::target_at(cx) {
                server::goal_face(id, server::yaw_to(pos, tpos));
                cx.look_at(teye);
                return;
            }
        }
        let y = f64::from(facing).to_radians();
        let ahead = [pos[0] - y.sin() * 3.0, pos[1] + 1.5, pos[2] + y.cos() * 3.0];
        cx.look_at(ahead);
    }
}

pub struct Staggered {
    kind: String,
}

impl Goal for Staggered {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE.union(GoalFlags::LOOK)
    }
    fn name(&self) -> &'static str {
        "GoudaTryCombatStagger"
    }
    fn requires_update_every_tick(&self) -> bool {
        true
    }
    fn is_interruptable(&self) -> bool {
        false
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        let id = cx.mob().entity().id();
        let now = game_time(cx);
        matches!(server::goal_view(id, &self.kind, now).active, Some((MoveId::Stagger, _, _)))
    }
    fn start(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
    }
}
