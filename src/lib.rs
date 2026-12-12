//! GoudaTry for Horizon (Minecraft 26.3 in Rust). One mod, one folder per feature under
//! `src/<feature>/`; this file wires the features into Horizon's hooks.

mod injury;
mod math;
mod terrain;

use injury::items::{BANDAGE, SPLINT, Supply};
use mod_api::{
    AttackEntityEvent, ClientHost, ClientResourcesReloadedEvent, ClientTickPostEvent, EntityJoinLevelEvent,
    EntitySizeEvent, Flow, GuiDraw, Hand, HealthHudEvent, HearsProjectileImpactsEvent, Hooks, Host, HostSide,
    InteractionResult, Item, ItemModelRangePropertyEvent, ItemModelSelectPropertyEvent, ItemsEvent,
    KeyMappingPreEvent, LeftClickBlockEvent, LevelRandomHost, LivingDamagePreEvent, LivingIncomingDamageEvent,
    MovementInputEvent, PlayerLoggedInEvent, PlayerLoggedOutEvent, PlayerRespawnedEvent, PlayerTotemEvent,
    ProjectileImpactEvent, RegisterRangeSelectItemModelPropertyEvent, RegisterSelectItemModelPropertyEvent,
    Registrar, RegisterCommandsEvent, RegistrationContext, RenderArmEvent, RenderHandEvent, RenderPlayerPostEvent,
    RenderLivingPreEvent, RenderPlayerPreEvent, RenderWornEquipmentEvent, RightClickBlockEvent, RightClickItemEvent, RunModCommandEvent,
    ServerHost, ServerTickEvent, ServerTickPhase, StandaloneModelsEvent, SubmitCustomGeometryEvent,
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
        let mut limb = Item::new(injury::limbs::SEVERED_LIMB, "minecraft:paper");
        limb.max_stack_size = Some(1);
        event.items.push(limb);
        let mut head = Item::new(injury::limbs::SEVERED_HEAD, "minecraft:paper");
        head.max_stack_size = Some(1);
        event.items.push(head);
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // Always full ids: a bare name resolves to minecraft:.
        let bandage = r.item_key(BANDAGE);
        r.item_part(bandage, Supply::Bandage);
        let splint = r.item_key(SPLINT);
        r.item_part(splint, Supply::Splint);
        injury::net::register(r);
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

    fn entity_join_level(&self, _host: &mut dyn ServerHost, event: &mut EntityJoinLevelEvent<'_>) -> Flow {
        if event.kind == "minecraft:item" {
            injury::limbs::on_entity_join(event.entity);
        } else if matches!(event.kind, "minecraft:frog" | "minecraft:mannequin" | "minecraft:armor_stand") {
            injury::limbs::on_shell_join(event.entity);
        }
        Flow::Continue
    }

    fn entity_size(&self, host: &dyn Host, event: &mut EntitySizeEvent<'_>) {
        if !matches!(event.pose, mod_api::Pose::Standing | mod_api::Pose::Crouching) {
            return;
        }
        let id = event.entity.id();
        let _ = host;
        // The server's registry answers on a server (and in single player, where both sides share
        // this mod's state and the same body); a client of a remote server only knows its own.
        // Start from vanilla's size for this pose, not `old_size`: once we've shrunk the box,
        // `old_size` is our own answer and would read as already-short, undoing the stance.
        let vanilla = *event.size;
        let size = injury::server::stance_size(id, vanilla).or_else(|| {
            let c = injury::client::client();
            (c.local_entity == Some(id))
                .then(|| c.body.as_ref().map(|b| b.stance_drop()))
                .flatten()
                .and_then(|d| injury::server::stance_box(d, vanilla))
        });
        if let Some(s) = size {
            *event.size = s;
        }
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
        injury::visuals::tick(host);
        injury::blood::tick(&*host);
    }

    fn client_resources_reloaded(&self, _host: &mut dyn ClientHost, _event: &mut ClientResourcesReloadedEvent) {
        injury::blood::resources_reloaded();
    }

    fn standalone_models(&self, _cx: &RegistrationContext, event: &mut StandaloneModelsEvent<'_>) {
        event.models.push(injury::blood::DROP_MODEL.into());
    }

    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        injury::blood::submit(host, event);
    }

    fn key_mapping_pre(&self, host: &mut dyn ClientHost, event: &mut KeyMappingPreEvent<'_>) -> Flow {
        if event.mapping == "key.use" && injury::client::use_key(host, event.pressed) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn render_living_pre(&self, host: &dyn ClientHost, event: &mut RenderLivingPreEvent<'_>) -> Flow {
        injury::render::living_pre(host, event)
    }

    fn render_player_pre(&self, host: &dyn ClientHost, event: &mut RenderPlayerPreEvent<'_>) -> Flow {
        injury::render::player_pre(event);
        injury::visuals::player_pre(host, event);
        Flow::Continue
    }

    fn render_player_post(&self, host: &dyn ClientHost, event: &mut RenderPlayerPostEvent<'_>) {
        injury::render::player_post(host, event);
        injury::visuals::player_post(host, event);
    }

    fn render_worn_equipment(&self, _host: &dyn ClientHost, event: &mut RenderWornEquipmentEvent<'_>) {
        injury::render::worn_equipment(event);
    }

    fn render_arm(&self, host: &dyn ClientHost, event: &mut RenderArmEvent<'_>) -> Flow {
        if matches!(injury::render::arm(host, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        if injury::visuals::arm(host, event) { Flow::Cancel } else { Flow::Continue }
    }

    fn render_hand(&self, host: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
        injury::render::hand(host, event)
    }

    fn register_select_item_model_property(&self, _cx: &RegistrationContext, event: &mut RegisterSelectItemModelPropertyEvent<'_>) {
        event.properties.push("goudatry:limb_kind".into());
    }

    fn register_range_select_item_model_property(
        &self,
        _cx: &RegistrationContext,
        event: &mut RegisterRangeSelectItemModelPropertyEvent<'_>,
    ) {
        event.properties.push("goudatry:limb_age".into());
    }

    fn item_model_select_property(&self, _host: &dyn ClientHost, event: &mut ItemModelSelectPropertyEvent<'_>) {
        if event.property == "goudatry:limb_kind" {
            *event.value = injury::limbs::limb_data(event.stack).map(|(r, slim, _)| injury::limbs::limb_kind(r, slim).to_string());
        }
    }

    fn item_model_range_property(&self, host: &dyn ClientHost, event: &mut ItemModelRangePropertyEvent<'_>) {
        if event.property == "goudatry:limb_age" {
            let now = host
                .local_player()
                .and_then(|p| p.entity().level(host))
                .and_then(|l| l.game_time(host))
                .unwrap_or(0);
            event.value = injury::limbs::limb_data(event.stack).map_or(0.0, |(_, _, at)| (now - at).max(0) as f32);
        }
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
