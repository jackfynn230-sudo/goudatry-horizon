//! The mob goals. The zombie family's `Attack` runs the move the server picked and holds the
//! MOVE and LOOK locks through wind-up, strike and recovery (and through a stagger), above
//! vanilla's melee goal. Other hostiles get `Staggered`, which only holds them still while their
//! poise is broken. The goals decide; `server::tick` sweeps the arcs and writes to the world.

use super::moves::{Family, MoveId};
use super::server;
use crate::math::*;
use mod_api::{EntityPart, Goal, GoalContext, GoalFlags, GoalRegistrar};

/// Above every vanilla goal of these mobs (a drowned's go-to-water goal is 1).
const PRIORITY: i32 = 0;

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
        // Also registers the mob with the server's registry on its first call.
        server::goal_view(id, &self.kind, now).active.is_some()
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
        let Some((mv, _t, facing, aim)) = server::goal_view(id, &self.kind, now).active else { return };
        let host = cx.host();
        let Some(pos) = cx.mob().entity().position(host) else { return };
        if let (Some(aim), false) = (aim, matches!(mv, MoveId::Stagger | MoveId::Hold)) {
            // Still tracking: close in to striking distance, eyes on the target.
            let dist = ((aim[0] - pos[0]).powi(2) + (aim[2] - pos[2]).powi(2)).sqrt();
            if dist > 0.9 {
                cx.move_to(aim, 1.0);
            } else {
                cx.stop_navigation();
            }
            cx.look_at(add(aim, [0.0, 1.5, 0.0]));
            return;
        }
        cx.stop_navigation();
        let y = f64::from(facing).to_radians();
        cx.look_at([pos[0] - y.sin() * 3.0, pos[1] + 1.5, pos[2] + y.cos() * 3.0]);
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
        matches!(server::goal_view(id, &self.kind, now).active, Some((MoveId::Stagger, _, _, _)))
    }
    fn start(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
    }
}
