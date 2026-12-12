//! Bandage and splint: right-click treats your own most urgent wound, instantly
//! (`MedicalSupplyItem`). 20-tick cooldown; one is used up unless in creative.

use super::server::{hand_available, server};
use mod_api::{GameMode, HostSide, InteractionResult, ItemPart, UseItemEvent};

pub const BANDAGE: &str = "goudatry:bandage";
pub const SPLINT: &str = "goudatry:splint";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Supply {
    Bandage,
    Splint,
}

#[mod_api::horizon_part]
impl ItemPart for Supply {
    fn use_item(&self, host: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let host = match host {
            // The server decides; the client only predicts.
            HostSide::Client(_) => return Some(InteractionResult::Consume),
            HostSide::Server(host) => host,
        };
        let player = host.player(event.player)?;
        let creative = matches!(player.game_mode(&*host), Some(GameMode::Creative));
        let message = {
            let mut s = server();
            let uuid = event.player;
            let Some(body) = s.bodies.get_mut(&uuid) else { return Some(InteractionResult::Fail) };
            if !hand_available(body, mod_api::Hand::Main) && !hand_available(body, mod_api::Hand::Off) {
                Err("You need a working hand to treat wounds.")
            } else {
                match self {
                    Supply::Bandage => match body.bandage_target() {
                        Some(r) => {
                            body.bandage(r);
                            Ok(format!("Bandaged {}.", r.label()))
                        }
                        None => Err("No wound needs a bandage."),
                    },
                    Supply::Splint => match body.splint_target() {
                        Some(r) => {
                            body.splint(r);
                            Ok(format!("Splinted {}.", r.label()))
                        }
                        None => Err("No unsplinted fracture."),
                    },
                }
            }
            .inspect(|_| {
                s.dirty.insert(uuid);
            })
        };
        match message {
            Err(text) => {
                let _ = player.action_bar(host, mod_api::Text::literal(text));
                Some(InteractionResult::Fail)
            }
            Ok(text) => {
                let _ = player.action_bar(host, mod_api::Text::literal(text));
                let group = host.item_cooldown_group(event.stack);
                player.set_item_cooldown(host, &group, 20);
                if !creative {
                    let mut rest = event.stack.clone();
                    let left = rest.count().saturating_sub(1);
                    let stack = if left == 0 { None } else { rest.set_count(left).ok().map(|_| rest) };
                    if let Some(living) = host.living(player.entity()) {
                        let _ = living.set_hand_item(host, event.hand, stack);
                    }
                }
                let sound = if *self == Supply::Bandage { "goudatry:injury.bandage" } else { "goudatry:injury.set_bone" };
                if let (Some(level), Some(pos)) = (player.level(&*host), player.entity().position(&*host)) {
                    level.play_sound(host, sound, pos, mod_api::SoundSource::Players, 0.8, 1.0);
                }
                Some(InteractionResult::SuccessServer)
            }
        }
    }
}
