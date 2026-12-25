use crate::combat::{
    compute_effective_armor, compute_hit_zone, is_oblique_angle, penetration_at_distance, AmmoType,
    HitZone,
};
use crate::hex::Hex;
use crate::state::{GameState, Tank, Terrain, FIRE_AP_COST, OVERWATCH_AP_COST, SMOKE_AP_COST};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum AiCommand {
    Move { unit_id: u32, q: i32, r: i32 },
    Fire { attacker_id: u32, target_id: u32, ammo: AmmoType },
    Smoke { unit_id: u32, q: i32, r: i32 },
    Overwatch { unit_id: u32 },
}

/// Planifica todas las acciones de la facción activa según dificultad:
/// 0 = Recluta (menos agresiva, sin humo ni emboscadas)
/// 1 = Veterano (equilibrada, busca cobertura, flanqueos y humo defensivo)
/// 2 = Mariscal (flanqueos óptimos, humo defensivo y emboscadas Overwatch)
pub fn plan_turn(state: &mut GameState, difficulty: u8) -> Vec<AiCommand> {
    if state.winner.is_some() {
        return Vec::new();
    }

    let faction = state.active_faction;
    let unit_ids: Vec<u32> = state
        .units
        .iter()
        .filter(|u| u.is_alive() && u.faction == faction)
        .map(|u| u.id)
        .collect();

    let mut commands = Vec::new();

    for unit_id in unit_ids {
        if state.winner.is_some() {
            break;
        }
        // 1. Evaluar si conviene moverse antes de disparar
        if let Some(best_move) = choose_best_move(state, unit_id, difficulty) {
            let events = state.move_unit(unit_id, best_move);
            if !events.is_empty() {
                commands.push(AiCommand::Move {
                    unit_id,
                    q: best_move.q,
                    r: best_move.r,
                });
            }
        }

        // 2. Disparar mientras tenga AP suficiente y objetivos visibles en rango/LoS
        loop {
            if state.winner.is_some() {
                break;
            }
            let Some((target_id, ammo)) = choose_best_shot(state, unit_id, difficulty) else {
                break;
            };
            let events = state.fire_at(unit_id, target_id, ammo);
            if events.is_empty() {
                break;
            }
            commands.push(AiCommand::Fire {
                attacker_id: unit_id,
                target_id,
                ammo,
            });
        }

        // 3. Humo defensivo (Veterano y Mariscal)
        if difficulty >= 1 {
            if let Some(u) = state.units.iter().find(|u| u.id == unit_id && u.is_alive()) {
                let damaged = u.hp * 2 <= u.max_hp;
                if damaged
                    && u.smoke_charges > 0
                    && u.ap >= SMOKE_AP_COST
                    && !state.has_smoke_at(u.pos)
                {
                    let pos = u.pos;
                    let exposed = state.units.iter().any(|e| {
                        e.is_alive()
                            && e.faction != u.faction
                            && e.pos.distance(pos) <= e.attack_range
                            && state.has_line_of_sight(e.pos, pos)
                    });
                    if exposed {
                        let evs = state.deploy_smoke(unit_id, pos);
                        if !evs.is_empty() {
                            commands.push(AiCommand::Smoke {
                                unit_id,
                                q: pos.q,
                                r: pos.r,
                            });
                        }
                    }
                }
            }
        }

        // 4. Emboscada Overwatch (solo Mariscal) si sobran AP y no hay blancos actuales
        if difficulty >= 2 {
            if let Some(u) = state.units.iter().find(|u| u.id == unit_id && u.is_alive()) {
                if u.ap >= OVERWATCH_AP_COST && !u.overwatch {
                    let evs = state.set_overwatch(unit_id);
                    if !evs.is_empty() {
                        commands.push(AiCommand::Overwatch { unit_id });
                    }
                }
            }
        }
    }

    commands
}

fn choose_best_move(state: &GameState, unit_id: u32, difficulty: u8) -> Option<Hex> {
    let unit = state.units.iter().find(|u| u.id == unit_id && u.is_alive())?.clone();
    if unit.ap == 0 {
        return None;
    }

    let reachable = state.get_reachable_hexes(unit_id);
    if reachable.is_empty() {
        return None;
    }

    let visible = state.compute_visible_hexes(unit.faction);
    let visible_enemies: Vec<Tank> = state
        .units
        .iter()
        .filter(|u| u.is_alive() && u.faction != unit.faction && visible.contains(&u.pos))
        .cloned()
        .collect();

    let mut best_hex: Option<Hex> = None;
    let mut best_score = score_position(state, &unit, unit.pos, 0, &visible_enemies, difficulty);

    for candidate in reachable {
        let hex = Hex::new(candidate.q, candidate.r);
        let score = score_position(state, &unit, hex, candidate.cost, &visible_enemies, difficulty);
        if score > best_score + 0.5 {
            best_score = score;
            best_hex = Some(hex);
        }
    }

    best_hex
}

fn score_position(
    state: &GameState,
    unit: &Tank,
    pos: Hex,
    move_cost: u8,
    visible_enemies: &[Tank],
    difficulty: u8,
) -> f64 {
    let terrain = state.tiles.get(&pos).copied().unwrap_or(Terrain::Plains);
    let ap_left = unit.ap.saturating_sub(move_cost);
    let mut score = 0.0;

    let cover_weight = match difficulty {
        0 => 0.4,
        1 => 1.0,
        _ => 1.35,
    };

    score += match terrain {
        Terrain::Forest => 18.0 * cover_weight,
        Terrain::Hill => 14.0 * cover_weight,
        Terrain::Plains => 0.0,
        Terrain::Water => -1000.0,
    };

    if !visible_enemies.is_empty() {
        let mut best_shot_value = 0.0;
        let mut min_dist = u32::MAX;

        for enemy in visible_enemies {
            let dist = pos.distance(enemy.pos);
            if dist < min_dist {
                min_dist = dist;
            }
            if ap_left >= FIRE_AP_COST
                && dist > 0
                && dist <= unit.attack_range
                && state.has_line_of_sight(pos, enemy.pos)
            {
                let shot_val = evaluate_shot_value(state, unit, pos, enemy, difficulty).0;
                if shot_val > best_shot_value {
                    best_shot_value = shot_val;
                }
            }
        }

        if best_shot_value > 0.0 {
            score += 45.0 + best_shot_value;
        } else {
            score -= (min_dist as f64 - 3.0).abs() * 8.0;
        }
    } else {
        let col_approx = pos.q as f64 + (pos.r as f64) * 0.5;
        let current_col = unit.pos.q as f64 + (unit.pos.r as f64) * 0.5;
        let progress_west = current_col - col_approx;
        score += progress_west * if difficulty == 0 { 8.0 } else { 12.0 };

        let center_row_dist = (pos.r as f64 - 4.5).abs();
        score -= center_row_dist * 1.5;
    }

    score -= (move_cost as f64) * 0.8;
    score
}

fn choose_best_shot(state: &GameState, unit_id: u32, difficulty: u8) -> Option<(u32, AmmoType)> {
    let attacker = state.units.iter().find(|u| u.id == unit_id && u.is_alive())?;
    if attacker.ap < FIRE_AP_COST {
        return None;
    }

    let targets = state.get_attackable_units(unit_id);
    if targets.is_empty() {
        return None;
    }

    let mut best: Option<(u32, AmmoType, f64)> = None;
    for t_info in targets {
        let Some(enemy) = state.units.iter().find(|u| u.id == t_info.unit_id && u.is_alive()) else {
            continue;
        };
        let (val, ammo) = evaluate_shot_value(state, attacker, attacker.pos, enemy, difficulty);
        if best.map_or(true, |(_, _, best_val)| val > best_val) {
            best = Some((enemy.id, ammo, val));
        }
    }

    best.map(|(id, ammo, _)| (id, ammo))
}

fn evaluate_shot_value(
    state: &GameState,
    attacker: &Tank,
    from_pos: Hex,
    enemy: &Tank,
    difficulty: u8,
) -> (f64, AmmoType) {
    let dist = from_pos.distance(enemy.pos);
    let terrain = state.tiles.get(&enemy.pos).copied().unwrap_or(Terrain::Plains);
    let zone = compute_hit_zone(from_pos, enemy.pos, enemy.hull_facing);
    let eff_armor = compute_effective_armor(enemy, zone, terrain);
    let oblique = is_oblique_angle(from_pos, enemy.pos, enemy.hull_facing);

    let ap_pen = penetration_at_distance(attacker.penetration, dist, AmmoType::AP);
    let flank_scale = match difficulty {
        0 => 0.4,
        1 => 1.0,
        _ => 1.5,
    };
    let zone_bonus = match zone {
        HitZone::Rear => 45.0 * flank_scale,
        HitZone::Side => 25.0 * flank_scale,
        HitZone::Front => 5.0,
    };

    // En Recluta siempre dispara AP; en Veterano/Mariscal alterna AP/HE inteligentemente
    let ammo = if difficulty == 0 {
        AmmoType::AP
    } else if (ap_pen as f64) >= (eff_armor as f64) * 0.95 && !(oblique && enemy.hp <= 15) {
        AmmoType::AP
    } else {
        AmmoType::HE
    };

    let pen_margin = match ammo {
        AmmoType::AP => (ap_pen as f64 - eff_armor as f64).clamp(-30.0, 60.0) * 0.5,
        AmmoType::HE => 10.0,
    };

    let finish_bonus = if enemy.hp <= attacker.base_damage {
        if difficulty >= 2 { 50.0 } else { 30.0 }
    } else {
        0.0
    };

    let score = 20.0 + zone_bonus + pen_margin + finish_bonus - (dist as f64) * 2.0;
    (score, ammo)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Faction;

    #[test]
    fn test_ai_plans_turn_for_axis() {
        let mut state = GameState::new(42);
        state.active_faction = Faction::Axis;
        let cmds = plan_turn(&mut state, 2);
        assert!(
            !cmds.is_empty(),
            "La IA del Eje debe emitir comandos de avance, ataque o emboscada"
        );
    }
}
