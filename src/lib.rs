//! GoudaTry for Horizon (Minecraft 26.3 in Rust). One mod, one folder per feature under
//! `src/<feature>/`; this file wires the features into Horizon's hooks.

mod injury;
mod math;
mod terrain;

use injury::items::{BANDAGE, SPLINT, Supply};
use mod_api::{
    AttackEntityEvent, ClientHost, ClientTickPostEvent, Flow, GuiDraw, Hand, HealthHudEvent,
    HearsProjectileImpactsEvent, Hooks, HostSide, InteractionResult, Item, ItemsEvent, LeftClickBlockEvent,
    LevelRandomHost, LivingDamagePreEvent, LivingIncomingDamageEvent, MovementInputEvent, PlayerLoggedInEvent,
    PlayerLoggedOutEvent, PlayerRespawnedEvent, PlayerTotemEvent, ProjectileImpactEvent, Registrar,
    RegisterCommandsEvent, RegistrationContext, RightClickBlockEvent, RightClickItemEvent, RunModCommandEvent,
    ServerHost, ServerTickEvent, ServerTickPhase,
};

#[derive(Default)]
struct GoudaTry;

#[mod_api::horizon_mod]
impl Hooks for GoudaTry {
    // ---- registration ----

    fn items(&self, _cx: &RegistrationContext, event: &mut ItemsEvent<'_>) {
        let mut bandage = Item::new(BANDAGE, "minecraft:paper");
        bandage.max_stack_size = Some(16);
        event.items.push(bandage);
        let mut splint = Item::new(SPLINT, "minecraft:stick");
        splint.max_stack_size = Some(16);
        event.items.push(splint);
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // Always full ids: a bare name resolves to minecraft:.
        let bandage = r.item_key(BANDAGE);
        r.item_part(bandage, Supply::Bandage);
        let splint = r.item_key(SPLINT);
        r.item_part(splint, Supply::Splint);
        terrain::register(r);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        injury::commands::register(event.commands);
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        if injury::commands::run(host, event) { Flow::Cancel } else { Flow::Continue }
    }

    // ---- damage ----

    fn hears_projectile_impacts(&self, _host: &dyn mod_api::Host, event: &mut HearsProjectileImpactsEvent) {
        event.hears = true;
    }

    fn projectile_impact(&self, host: &mut dyn ServerHost, event: &mut ProjectileImpactEvent<'_>) -> Flow {
        injury::server::on_projectile_impact(&*host, event);
        Flow::Continue
    }

    fn living_incoming_damage(&self, _level: &mut dyn LevelRandomHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
        injury::server::on_incoming_damage(event);
        Flow::Continue
    }

    fn living_damage_pre(&self, _level: &mut dyn LevelRandomHost, event: &mut LivingDamagePreEvent<'_>) {
        injury::server::on_damage_pre(event);
    }

    // ---- players ----

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            injury::server::tick(host);
        }
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        injury::server::load_body(host, event.player);
    }

    fn player_logged_out(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        injury::server::unload_body(host, event.player);
    }

    fn player_respawned(&self, _host: &mut dyn ServerHost, event: &mut PlayerRespawnedEvent<'_>) {
        injury::server::fresh_body(event.player);
    }

    fn player_totem(&self, _host: &mut dyn ServerHost, event: &mut PlayerTotemEvent<'_>) {
        injury::server::on_totem(event.player);
    }

    // ---- hand and leg gating ----

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        if injury::hand_blocked(&host, event.click.player, event.click.hand) {
            *event.cancellation_result = InteractionResult::Fail;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        if injury::hand_blocked(&host, event.click.player, event.click.hand) {
            *event.cancellation_result = InteractionResult::Fail;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn attack_entity(&self, host: &mut dyn ServerHost, _event: &mut AttackEntityEvent<'_>) -> Flow {
        main_hand_blocked(host)
    }

    fn left_click_block(&self, host: &mut dyn ServerHost, _event: &mut LeftClickBlockEvent) -> Flow {
        main_hand_blocked(host)
    }

    // ---- client ----

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        injury::client::tick(host);
    }

    fn health_hud(&self, _host: &mut dyn ClientHost, event: &mut HealthHudEvent<'_>) -> Option<Vec<GuiDraw>> {
        injury::client::health_hud(event)
    }

    fn movement_input(&self, _host: &dyn ClientHost, event: &mut MovementInputEvent) {
        // Both legs out: no sprinting (the server also forces it off).
        if injury::client::client().body.as_ref().is_some_and(|b| b.impairment().legs_unavailable == 2) {
            event.sprint = false;
        }
    }
}

fn main_hand_blocked(host: &mut dyn ServerHost) -> Flow {
    let Some(player) = host.players().acting_player() else { return Flow::Continue };
    let blocked = injury::server::server()
        .bodies
        .get(&player.uuid())
        .is_some_and(|b| !injury::server::hand_available(b, Hand::Main));
    if blocked { Flow::Cancel } else { Flow::Continue }
}
