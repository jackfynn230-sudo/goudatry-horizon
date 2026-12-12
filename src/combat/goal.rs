//! The mob goals. A moveset family's `Attack` (the zombie family, and pass 2's skeletons, wither
//! skeletons, piglin brutes and witches; pass 2b's piglins, zombified piglins, vindicators,
//! pillagers and vexes) runs the move the server picked and holds the MOVE and LOOK locks
//! through wind-up, strike and recovery (and through a stagger), above vanilla's melee goal. A
//! vex is held between its charges too, so vanilla's unannounced charge never runs. Other hostiles get `Staggered`, which only holds them still while their
//! poise is broken. The goals decide; `server::tick` sweeps the arcs and writes to the world.

use super::moves::{self, Family, MoveId};
use super::server;
use crate::math::*;
use mod_api::{EntityPart, Goal, GoalContext, GoalFlags, GoalRegistrar};

/// Above every vanilla goal of these mobs (a drowned's go-to-water goal is 1).
const PRIORITY: i32 = 0;
/// How fast a witch backs off after a throw (the navigation's speed multiplier).
const RETREAT_SPEED: f64 = 1.25;

pub struct ZombieGoals;

#[mod_api::horizon_part]
impl EntityPart for ZombieGoals {
    fn register_goals(&self, goals: &mut GoalRegistrar<'_>) {
        let kind = goals.mob().id().to_string();
        goals.add_goal(PRIORITY, Downed);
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
        goals.add_goal(PRIORITY, Downed);
        goals.add_goal(PRIORITY, Staggered { kind });
    }
}

/// Mobs with no fight of ours (a villager, a cow) still lie still when knocked down.
pub struct DownedGoals;

#[mod_api::horizon_part]
impl EntityPart for DownedGoals {
    fn register_goals(&self, goals: &mut GoalRegistrar<'_>) {
        goals.add_goal(PRIORITY, Downed);
    }
}

/// Knocked flat (injury Phase 3): holds every lock, so the mob neither walks, looks, jumps nor
/// attacks until it gets up.
pub struct Downed;

impl Goal for Downed {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE.union(GoalFlags::LOOK).union(GoalFlags::JUMP)
    }
    fn name(&self) -> &'static str {
        "GoudaTryDowned"
    }
    fn requires_update_every_tick(&self) -> bool {
        true
    }
    fn is_interruptable(&self) -> bool {
        false
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        crate::ragdoll::server::is_down(cx.mob().entity().id())
    }
    fn start(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
    }
}

fn game_time(cx: &GoalContext<'_>) -> i64 {
    let host = cx.host();
    cx.mob().entity().level(host).and_then(|l| l.game_time(host)).unwrap_or_else(|| server::combat().now + 1)
}

/// Carries out the move the server picked (`server::tick` decides from the distance to the
/// target, with the full world to read; a goal only sees other entities through the tick's
/// snapshot). Holds MOVE and LOOK from the wind-up to the end of the recovery.
pub struct Attack {
    #[allow(dead_code)]
    family: Family,
    kind: String,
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
        // Also registers the mob with the server's registry on its first call. A vex is held
        // between its charges too, circling as the server steers it.
        let v = server::goal_view(id, &self.kind, now);
        v.active.is_some() || v.hold
    }

    fn can_continue(&mut self, cx: &mut GoalContext<'_>) -> bool {
        self.can_use(cx)
    }

    fn start(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
    }

    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        let id = cx.mob().entity().id();
        let now = game_time(cx);
        let Some(g) = server::goal_view(id, &self.kind, now).active else {
            // Held between moves: the server steers it; vanilla's navigation stays off.
            cx.stop_navigation();
            return;
        };
        let host = cx.host();
        let Some(pos) = cx.mob().entity().position(host) else { return };
        let y = f64::from(g.facing).to_radians();
        let ahead = [pos[0] - y.sin() * 3.0, pos[1] + 1.5, pos[2] + y.cos() * 3.0];
        // Backing off after a throw, still facing the way it threw.
        if let Some(to) = g.retreat {
            cx.move_to(to, RETREAT_SPEED);
            cx.look_at(ahead);
            return;
        }
        if let (Some(aim), false) = (g.aim, matches!(g.mv, MoveId::Stagger | MoveId::Hold)) {
            // Still tracking: close in to striking distance (unless it throws from where it
            // stands), eyes on the target.
            let dist = ((aim[0] - pos[0]).powi(2) + (aim[2] - pos[2]).powi(2)).sqrt();
            if dist > 0.9 && !moves::get(g.mv).stand {
                cx.move_to(aim, 1.0);
            } else {
                cx.stop_navigation();
            }
            cx.look_at(add(aim, [0.0, 1.5, 0.0]));
            return;
        }
        cx.stop_navigation();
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
        server::goal_view(id, &self.kind, now).active.is_some_and(|g| g.mv == MoveId::Stagger)
    }
    fn start(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
    }
}
