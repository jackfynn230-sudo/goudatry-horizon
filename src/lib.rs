//! GoudaTry for Horizon (Minecraft 26.3 in Rust). One mod, one folder per feature under
//! `src/<feature>/`; this file wires the features into Horizon's hooks.

mod city;
mod combat;
mod ragdoll;
mod injury;
mod math;
mod terrain;

use injury::items::{BANDAGE, SPLINT, Supply};
use mod_api::{
    AttackEntityEvent, CalculatePlayerTurnEvent, CameraPoseEvent, RenderGuiPostEvent, RenderFramePreEvent, ClientHost, EntityInvulnerabilityCheckEvent, LevelSide, LivingShieldBlockEvent, MouseScrollingEvent,
    PlayerTickPreEvent, RenderLivingPostEvent, ClientResourcesReloadedEvent, ClientTickPostEvent, EntityJoinLevelEvent,
    EntitySizeEvent, Flow, GuiDraw, Hand, HealthHudEvent, HearsProjectileImpactsEvent, Hooks, Host, HostSide,
    BlocksEvent, InteractionResult, Item, ItemModelRangePropertyEvent, ItemModelSelectPropertyEvent, ItemsEvent,
    EntityInteractEvent, InteractionKeyMappingTriggeredEvent, LivingDropsEvent, MenuClickedEvent, MenuClosedEvent,
    KeyMappingPreEvent, LeftClickBlockEvent, LivingDeathEvent, LevelRandomHost, LivingDamagePreEvent, LivingIncomingDamageEvent,
    MovementInputEvent, PlayerLoggedInEvent, PlayerLoggedOutEvent, PlayerRespawnedEvent, PlayerTotemEvent,
    ProjectileImpactEvent, RegisterRangeSelectItemModelPropertyEvent, RegisterSelectItemModelPropertyEvent,
    Registrar, RegisterCommandsEvent, RegistrationContext, RenderArmEvent, RenderHandEvent, RenderPlayerPostEvent,
    RenderLivingPreEvent, RenderPlayerPreEvent, RenderWornEquipmentEvent, RightClickBlockEvent, RightClickItemEvent, RunModCommandEvent,
    ServerHost, ServerStartedEvent, ServerTickEvent, ServerTickPhase, StandaloneModelsEvent, SubmitCustomGeometryEvent,
};

#[derive(Default)]
struct GoudaTry;

#[mod_api::horizon_mod]
impl Hooks for GoudaTry {
    // ---- registration ----

    fn blocks(&self, _cx: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        terrain::blocks::declare(event.blocks);
    }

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
        combat::net::register(r);
        ragdoll::net::register(r);
        combat::client::register_keys(r);
        // The moveset families (the zombie family, and pass 2's skeletons, wither skeletons,
        // piglin brutes and witches) fight with movesets; every other hostile can at least be
        // staggered.
        for kind in combat::moves::Family::KINDS {
            r.entity_part(kind, combat::goal::ZombieGoals);
        }
        // Pass 4: the other hostiles.
        for kind in combat::beasts::KINDS {
            r.entity_part(kind, combat::goal::ZombieGoals);
        }
        for kind in combat::server::HOSTILES {
            if combat::moves::Family::of(kind).is_none() {
                r.entity_part(kind, combat::goal::StaggerGoals);
            }
        }
        // Everything else that can be knocked down lies still while it is (injury Phase 3).
        for kind in ragdoll::draw::KINDS {
            if combat::moves::Family::of(kind).is_none() && !combat::server::HOSTILES.contains(kind) {
                r.entity_part(kind, combat::goal::DownedGoals);
            }
        }
        terrain::register(r);
        city::register(r);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        injury::commands::register(event.commands);
        terrain::locate::register(event.commands);
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        if injury::commands::run(host, event) || terrain::locate::run(host, event) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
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
        // Combat first: a dodged, parried or leftover vanilla zombie hit never reaches the body.
        if combat::server::on_incoming(event) {
            combat::contact::clear(event.entity as u32);
            return Flow::Cancel;
        }
        injury::server::on_incoming_damage(event);
        Flow::Continue
    }

    fn entity_invulnerability_check(&self, level: LevelSide<'_>, event: &mut EntityInvulnerabilityCheckEvent<'_>) {
        let s = event.source;
        let has_source = s.causing != 0 || s.direct != 0 || s.position.is_some();
        if combat::server::invulnerable(&level, event.entity, s.damage_type, has_source) {
            event.invulnerable = true;
        }
    }

    fn play_level_sound_at_position(&self, host: HostSide, event: &mut mod_api::PlayLevelSoundAtPositionEvent<'_>) -> Flow {
        // Combat pass 4: a warden starting its sonic boom glows from the chest until it fires.
        if let HostSide::Server(_) = host {
            if event.sound.to_string() == "minecraft:entity.warden.sonic_charge" {
                combat::server::on_sonic_charge(event.position);
            }
        }
        Flow::Continue
    }

    fn play_level_sound_at_entity(&self, host: HostSide, event: &mut mod_api::PlayLevelSoundAtEntityEvent<'_>) -> Flow {
        // Combat pass 5: a goat lowering its head to ram glows at the horns (its ram stays
        // vanilla's, guarded and parried like any other hit).
        if let HostSide::Server(server) = host {
            let sound = event.sound.to_string();
            if sound == "minecraft:entity.goat.prepare_ram" || sound == "minecraft:entity.goat.screaming.prepare_ram" {
                if let Some(at) = event.entity.position(&*server) {
                    combat::server::on_goat_ram(at);
                }
            }
        }
        Flow::Continue
    }

    fn player_tick_pre(&self, host: HostSide, event: &mut PlayerTickPreEvent) {
        if let HostSide::Server(server) = host {
            combat::server::refund_sprint(server, event.player);
        }
    }

    fn living_shield_block(&self, _level: &mut dyn LevelRandomHost, event: &mut LivingShieldBlockEvent<'_>) {
        if event.block.blocked && combat::server::overrides_shield(event.entity) {
            event.block.blocked = false;
            event.block.blocked_damage = 0.0;
        }
    }

    fn living_damage_pre(&self, _level: &mut dyn LevelRandomHost, event: &mut LivingDamagePreEvent<'_>) {
        injury::server::on_damage_pre(event);
        // A hit may send the body flying (injury Phase 3's launch).
        ragdoll::server::watch_launch(event.entity as u32);
    }

    // ---- players ----

    fn server_started(&self, host: &mut dyn ServerHost, _event: &mut ServerStartedEvent) {
        // A new Wild Overworld never starts its players in the sea.
        terrain::spawn::on_server_started(host);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickStart { .. }) {
            terrain::spawn::on_server_tick(host);
            terrain::locate::on_server_tick(host);
        }
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            combat::server::tick(host);
            ragdoll::server::tick(host);
            injury::server::tick(host);
        }
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        injury::server::load_body(host, event.player);
    }

    fn player_logged_out(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        combat::server::forget_player(event.player);
        if let Some(p) = host.player(event.player) {
            ragdoll::server::forget(p.entity().id());
        }
        injury::server::unload_body(host, event.player);
    }

    fn player_respawned(&self, host: &mut dyn ServerHost, event: &mut PlayerRespawnedEvent<'_>) {
        combat::server::respawned(event.player);
        if let Some(p) = host.player(event.player) {
            ragdoll::server::forget(p.entity().id());
        }
        injury::server::fresh_body(event.player);
    }

    fn entity_join_level(&self, _host: &mut dyn ServerHost, event: &mut EntityJoinLevelEvent<'_>) -> Flow {
        if event.kind == "minecraft:item" {
            injury::limbs::on_entity_join(event.entity);
        } else if !event.loaded_from_disk && combat::server::shots::TRACKED.contains(&event.kind) {
            // Combat pass 4: a shooter's shot is held for its telegraph; any is met by guards.
            combat::server::shots::on_joined(event.entity, event.kind);
        } else if event.kind == "minecraft:evoker_fangs" && !event.loaded_from_disk {
            // Combat pass 2: the glowing crack ahead of each fang.
            combat::server::on_fang_joined(event.entity);
        } else if matches!(event.kind, "minecraft:frog" | "minecraft:mannequin" | "minecraft:armor_stand") {
            injury::limbs::on_shell_join(event.entity);
            if event.kind == "minecraft:frog" {
                ragdoll::server::on_frog_join(event.entity);
            }
        }
        Flow::Continue
    }

    fn entity_size(&self, host: &dyn Host, event: &mut EntitySizeEvent<'_>) {
        let id = event.entity.id();
        // Down: the lying box, whatever the pose. The server's registry, or a client's own news.
        if !matches!(event.pose, mod_api::Pose::Sleeping | mod_api::Pose::Dying) && (ragdoll::server::lying(id) || ragdoll::client::lying(id)) {
            *event.size = ragdoll::server::LYING;
            return;
        }
        if !matches!(event.pose, mod_api::Pose::Standing | mod_api::Pose::Crouching) {
            return;
        }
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

    fn living_death(&self, host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
        // Mobs ragdoll on death, players leave their body (injury Phase 3).
        ragdoll::server::on_death(&*host, event.entity, event.kind);
        Flow::Continue
    }

    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        // A dead player's items go into their body (the grave).
        if event.player.is_some() {
            ragdoll::grave::on_drops(&*host, event.entity, event.source.damage_type, event.drops);
        }
        Flow::Continue
    }

    fn menu_clicked(&self, _host: &mut dyn ServerHost, event: &mut MenuClickedEvent) {
        ragdoll::grave::on_click(event.uuid, event.window, event.slot);
    }

    fn menu_closed(&self, _host: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
        ragdoll::grave::on_closed(event.uuid, event.window);
    }

    fn entity_interact(&self, host: HostSide, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
        // A right-click on a grave's shell opens it (the client asks for clicks on the body).
        let HostSide::Server(host) = host else { return None };
        if event.kind != injury::limbs::SHELL_KIND || event.hand != mod_api::Hand::Main {
            return None;
        }
        let e = host.entity(event.entity as u32)?;
        let tag = e.name(&*host).and_then(|n| ragdoll::server::CorpseTag::parse(&n))?;
        let player = host.players().acting_player()?;
        tag.holds().then(|| {
            ragdoll::grave::ask(player.uuid(), event.entity as u32);
            InteractionResult::Success
        })
    }

    fn interaction_key_mapping_triggered(&self, host: &mut dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent) -> Flow {
        if event.key == mod_api::InteractionKey::Use
            && event.hand == mod_api::Hand::Main
            && event.attempt == mod_api::InteractionAttempt::Press
            && ragdoll::client::use_key(host)
        {
            event.swing_hand = false;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn player_totem(&self, _host: &mut dyn ServerHost, event: &mut PlayerTotemEvent<'_>) {
        injury::server::on_totem(event.player);
    }

    // ---- hand and leg gating ----

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        if injury::hand_blocked(&host, event.click.player, event.click.hand) || ragdoll::player_down(&host, event.click.player) {
            *event.cancellation_result = InteractionResult::Fail;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        if injury::hand_blocked(&host, event.click.player, event.click.hand) || ragdoll::player_down(&host, event.click.player) {
            *event.cancellation_result = InteractionResult::Fail;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn attack_entity(&self, host: &mut dyn ServerHost, event: &mut AttackEntityEvent<'_>) -> Flow {
        if matches!(main_hand_blocked(host), Flow::Cancel) {
            return Flow::Cancel;
        }
        // Swings cost stamina, and none land while staggered, grabbed or rolling.
        let Some(player) = host.players().acting_player() else { return Flow::Continue };
        // Out of combat mode a player's attack is vanilla's.
        if !combat::server::in_combat_mode(player.uuid()) {
            return Flow::Continue;
        }
        // Pass 3: a living thing hit with a moveset's item takes our arcs, not vanilla's blow
        // (GoudaTry's own weapons keep vanilla's).
        let held = host.living(player.entity()).and_then(|l| l.hand_item(&*host, Hand::Main)).filter(|st| st.count() > 0).map(|st| st.item().id(&*host));
        let living = event.kind != "minecraft:armor_stand" && host.entity(event.entity as u32).and_then(|e| host.living(e)).is_some();
        if living && combat::pmoves::class_of(held.as_deref()).is_some() {
            // Should a client have let the click through as vanilla's, it still swings.
            let pitch = player.entity().rotation(&*host).map_or(0.0, |r| r[1]);
            combat::server::pswing::on_attack(player, combat::server::pswing::LIGHT, event.entity, pitch);
            return Flow::Cancel;
        }
        if combat::server::on_player_attack(player.uuid()) { Flow::Continue } else { Flow::Cancel }
    }

    fn left_click_block(&self, host: &mut dyn ServerHost, _event: &mut LeftClickBlockEvent) -> Flow {
        main_hand_blocked(host)
    }

    // ---- client ----

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        injury::client::tick(host);
        combat::client::tick(host);
        ragdoll::client::tick(host);
        injury::visuals::tick(host);
        injury::blood::tick(&*host);
    }

    fn client_resources_reloaded(&self, _host: &mut dyn ClientHost, _event: &mut ClientResourcesReloadedEvent) {
        injury::blood::resources_reloaded();
        combat::render::reload();
        combat::beastdraw::reload();
        ragdoll::draw::reload();
    }

    fn standalone_models(&self, _cx: &RegistrationContext, event: &mut StandaloneModelsEvent<'_>) {
        event.models.push(injury::blood::DROP_MODEL.into());
    }

    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        injury::blood::submit(host, event);
        combat::render::submit(host, event);
    }

    fn key_mapping_pre(&self, host: &mut dyn ClientHost, event: &mut KeyMappingPreEvent<'_>) -> Flow {
        // Down: W/A/S/D are the escape, and nothing acts in the world.
        if ragdoll::client::key(host, event.mapping, event.pressed) {
            return Flow::Cancel;
        }
        if event.mapping == "key.use" && injury::client::use_key(host, event.pressed) {
            return Flow::Cancel;
        }
        if event.mapping == "key.attack" && combat::client::attack_key(host, event.pressed) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn render_living_pre(&self, host: &dyn ClientHost, event: &mut RenderLivingPreEvent<'_>) -> Flow {
        // A downed body is drawn as its ragdoll instead.
        if ragdoll::draw::living_pre(host, event) {
            return Flow::Cancel;
        }
        // A player mid-move (a swing, a weapon's guard, a roll) is drawn posed (pass 3).
        if combat::render::player_pre(host, event) {
            return Flow::Cancel;
        }
        // A stray or bogged mid-move is drawn whole by the combat renderer (its clothing on the
        // bent limbs).
        if combat::render::living_pre(host, event) {
            return Flow::Cancel;
        }
        // Pass 4: a spider, creeper, hoglin or ravager mid-move has its bent parts redrawn.
        combat::beastdraw::pre(host, event);
        injury::render::living_pre(host, event)
    }

    fn render_living_post(&self, host: &dyn ClientHost, event: &mut RenderLivingPostEvent<'_>) {
        combat::render::living_post(host, event);
        combat::beastdraw::post(host, event);
    }

    fn render_player_pre(&self, host: &dyn ClientHost, event: &mut RenderPlayerPreEvent<'_>) -> Flow {
        injury::render::player_pre(event);
        injury::visuals::player_pre(host, event);
        Flow::Continue
    }

    fn render_player_post(&self, host: &dyn ClientHost, event: &mut RenderPlayerPostEvent<'_>) {
        if ragdoll::draw::drawn(event.player.id) || combat::render::player_drawn(event.player.id) {
            return;
        }
        injury::render::player_post(host, event);
        injury::visuals::player_post(host, event);
    }

    fn render_worn_equipment(&self, host: &dyn ClientHost, event: &mut RenderWornEquipmentEvent<'_>) {
        injury::render::worn_equipment(event);
        combat::render::worn_equipment(host, event);
    }

    fn render_arm(&self, host: &dyn ClientHost, event: &mut RenderArmEvent<'_>) -> Flow {
        if ragdoll::client::local_down() {
            return Flow::Cancel;
        }
        if matches!(injury::render::arm(host, event), Flow::Cancel) {
            return Flow::Cancel;
        }
        if injury::visuals::arm(host, event) { Flow::Cancel } else { Flow::Continue }
    }

    fn render_hand(&self, host: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
        // Down: no hand in front of the face.
        if ragdoll::client::local_down() {
            return Flow::Cancel;
        }
        // Mid-move: the move's own arms and weapon (pass 3).
        if combat::render::hand(host, event) {
            return Flow::Cancel;
        }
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

    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        if combat::client::scroll(host, event) { Flow::Cancel } else { Flow::Continue }
    }

    fn render_frame_pre(&self, host: &mut dyn ClientHost, event: &mut RenderFramePreEvent) {
        combat::client::frame(host, event.world_partial_tick);
        ragdoll::client::set_partial(event.world_partial_tick);
    }

    fn camera_pose(&self, host: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        ragdoll::client::camera_pose(host, event);
        combat::client::camera_pose(host, event);
    }

    fn camera_roll(&self, host: &dyn ClientHost, event: &mut mod_api::CameraRollEvent) {
        combat::client::camera_roll(host, event);
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        ragdoll::client::hud(host, event.draw);
    }

    fn calculate_player_turn(&self, _host: &dyn ClientHost, event: &mut CalculatePlayerTurnEvent) {
        combat::client::player_turn(event);
    }

    fn movement_input(&self, host: &dyn ClientHost, event: &mut MovementInputEvent) {
        // Down: nothing moves (first, so no roll reads the keys).
        ragdoll::client::movement_input(event);
        combat::client::movement_input(host, event);
        // Both legs out: no sprinting (the server also forces it off).
        if injury::client::client().body.as_ref().is_some_and(|b| b.impairment().legs_unavailable == 2) {
            event.sprint = false;
        }
    }
}

fn main_hand_blocked(host: &mut dyn ServerHost) -> Flow {
    let Some(player) = host.players().acting_player() else { return Flow::Continue };
    // Down, or the main hand can't hold.
    let blocked = ragdoll::server::player_is_down(player.uuid())
        || injury::server::server().bodies.get(&player.uuid()).is_some_and(|b| !injury::server::hand_available(b, Hand::Main));
    if blocked { Flow::Cancel } else { Flow::Continue }
}
