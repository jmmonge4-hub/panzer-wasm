use crate::combat::{compute_effective_armor, compute_hit_zone, is_oblique_angle, penetration_at_distance, AmmoType, HitZone};
use crate::hex::Hex;
use crate::state::{GameState, Tank, Terrain, FIRE_AP_COST, SMOKE_AP_COST};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum AiCommand {
    Move { unit_id: u32, q: i32, r: i32 },
    Fire { attacker_id: u32, target_id: u32, ammo: AmmoType },
    Smoke { unit_id: u32, q: i32, r: i32 },
}

/// Planifica todas las acciones de la facción activa (movimientos, flanqueos, coberturas y disparos)
/// simulando cada paso sobre `state` para evitar colisiones o sobredisparos.
pub fn plan_turn(state: &mut GameState) -> Vec<AiCommand> {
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
        // 1. Evaluar si conviene moverse antes de disparar (flanquear, ganar cobertura o acercarse)
        if let Some(best_move) = choose_best_move(state, unit_id) {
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
            let Some((target_id, ammo)) = choose_best_shot(state, unit_id) else {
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

        // 3. Humo defensivo: si el tanque está gravemente dañado, tiene humo y AP, y un enemigo lo ve
        if let Some(u) = state.units.iter().find(|u| u.id == unit_id && u.is_alive()) {
            let damaged = u.hp * 2 <= u.max_hp;
            if damaged && u.smoke_charges > 0 && u.ap >= SMOKE_AP_COST && !state.has_smoke_at(u.pos)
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

    commands
}

fn choose_best_move(state: &GameState, unit_id: u32) -> Option<Hex> {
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

    // Candidatos: quedarse en la posición actual (coste 0) o moverse a un hexágono alcanzable
    let mut best_hex: Option<Hex> = None;
    let mut best_score = score_position(state, &unit, unit.pos, 0, &visible_enemies);

    for candidate in reachable {
        let hex = Hex::new(candidate.q, candidate.r);
        let score = score_position(state, &unit, hex, candidate.cost, &visible_enemies);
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
) -> f64 {
    let terrain = state.tiles.get(&pos).copied().unwrap_or(Terrain::Plains);
    let ap_left = unit.ap.saturating_sub(move_cost);
    let mut score = 0.0;

    // Cobertura táctica del terreno
    score += match terrain {
        Terrain::Forest => 18.0,
        Terrain::Hill => 14.0,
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
                let shot_val = evaluate_shot_value(state, unit, pos, enemy).0;
                if shot_val > best_shot_value {
                    best_shot_value = shot_val;
                }
            }
        }

        if best_shot_value > 0.0 {
            score += 45.0 + best_shot_value;
        } else {
            // Acercarse a un rango óptimo de disparo (3-4 hexes)
            score -= (min_dist as f64 - 3.0).abs() * 8.0;
        }
    } else {
        // Sin enemigos visibles: avanzar tácticamente hacia el centro-oeste (hacia los Aliados)
        // En coordenadas axiales, q + r/2 corresponde a la columna visual (menor = más al oeste)
        let col_approx = pos.q as f64 + (pos.r as f64) * 0.5;
        let current_col = unit.pos.q as f64 + (unit.pos.r as f64) * 0.5;
        let progress_west = current_col - col_approx;
        score += progress_west * 12.0;

        // Evitar pegarse demasiado a los bordes superior/inferior
        let center_row_dist = (pos.r as f64 - 4.5).abs();
        score -= center_row_dist * 1.5;
    }

    // Penalizar ligeramente moverse si no mejora la situación
    score -= (move_cost as f64) * 0.8;
    score
}

fn choose_best_shot(state: &GameState, unit_id: u32) -> Option<(u32, AmmoType)> {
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
        let (val, ammo) = evaluate_shot_value(state, attacker, attacker.pos, enemy);
        if best.map_or(true, |(_, _, best_val)| val > best_val) {
            best = Some((enemy.id, ammo, val));
        }
    }

    best.map(|(id, ammo, _)| (id, ammo))
}

/// Devuelve `(puntuación_táctica, munición_recomendada)` para un disparo desde `from_pos` a `enemy`.
fn evaluate_shot_value(
    state: &GameState,
    attacker: &Tank,
    from_pos: Hex,
    enemy: &Tank,
) -> (f64, AmmoType) {
    let dist = from_pos.distance(enemy.pos);
    let terrain = state.tiles.get(&enemy.pos).copied().unwrap_or(Terrain::Plains);
    let zone = compute_hit_zone(from_pos, enemy.pos, enemy.hull_facing);
    let eff_armor = compute_effective_armor(enemy, zone, terrain);
    let oblique = is_oblique_angle(from_pos, enemy.pos, enemy.hull_facing);

    let ap_pen = penetration_at_distance(attacker.penetration, dist, AmmoType::AP);
    let zone_bonus = match zone {
        HitZone::Rear => 45.0,
        HitZone::Side => 25.0,
        HitZone::Front => 5.0,
    };

    // Elegir AP si penetra con solvencia; usar HE si el blindaje es demasiado grueso o el enemigo está casi muerto
    let ammo = if (ap_pen as f64) >= (eff_armor as f64) * 0.95 && !(oblique && enemy.hp <= 15) {
        AmmoType::AP
    } else {
        AmmoType::HE
    };

    let pen_margin = match ammo {
        AmmoType::AP => (ap_pen as f64 - eff_armor as f64).clamp(-30.0, 60.0) * 0.5,
        AmmoType::HE => 10.0,
    };

    // Priorizar rematar enemigos con poca vida
    let finish_bonus = if enemy.hp <= attacker.base_damage { 35.0 } else { 0.0 };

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
        let cmds = plan_turn(&mut state);
        assert!(!cmds.is_empty(), "La IA del Eje debe emitir comandos de avance o ataque");
    }
}
