use crate::hex::Hex;
use crate::state::{Tank, Terrain};
use rand::Rng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AmmoType {
    AP,
    HE,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HitZone {
    Front,
    Side,
    Rear,
}

impl HitZone {
    pub fn armor_index(self) -> usize {
        match self {
            HitZone::Front => 0,
            HitZone::Side => 1,
            HitZone::Rear => 2,
        }
    }

    pub fn label_es(self) -> &'static str {
        match self {
            HitZone::Front => "frontal",
            HitZone::Side => "lateral",
            HitZone::Rear => "trasero",
        }
    }

    pub fn damage_multiplier(self) -> f64 {
        match self {
            HitZone::Front => 0.90,
            HitZone::Side => 1.15,
            HitZone::Rear => 1.45,
        }
    }
}

pub struct ShotOutcome {
    pub ammo: AmmoType,
    pub hit_zone: HitZone,
    pub effective_armor: u16,
    pub effective_penetration: u16,
    pub penetrated: bool,
    pub ricochet_by_angle: bool,
    pub damage: i32,
    pub message: String,
}

/// Determina si el impacto procedente de `attacker_pos` entra por el frontal, lateral o trasero
/// del objetivo según su `hull_facing`.
pub fn compute_hit_zone(attacker_pos: Hex, target_pos: Hex, target_hull_facing: u8) -> HitZone {
    let incoming_dir = target_pos.direction_to(attacker_pos);
    let diff = (incoming_dir as i8 - target_hull_facing as i8).rem_euclid(6);
    match diff {
        0 => HitZone::Front,
        3 => HitZone::Rear,
        _ => HitZone::Side,
    }
}

/// Indica si el disparo llega en ángulo oblicuo (60° o 120° respecto al frontal/trasero),
/// donde un proyectil AP tiene riesgo adicional de rebote por ángulo.
pub fn is_oblique_angle(attacker_pos: Hex, target_pos: Hex, target_hull_facing: u8) -> bool {
    let incoming_dir = target_pos.direction_to(attacker_pos);
    let diff = (incoming_dir as i8 - target_hull_facing as i8).rem_euclid(6);
    matches!(diff, 1 | 5)
}

/// Calcula el blindaje efectivo del objetivo incluyendo bonificación de cobertura del terreno.
pub fn compute_effective_armor(target: &Tank, hit_zone: HitZone, target_terrain: Terrain) -> u16 {
    let base_armor = target.armor[hit_zone.armor_index()];
    base_armor.saturating_add(target_terrain.cover_bonus())
}

/// Calcula la penetración base ajustada por distancia y tipo de munición.
pub fn penetration_at_distance(base_penetration: u16, distance: u32, ammo: AmmoType) -> u16 {
    match ammo {
        AmmoType::AP => {
            let falloff = distance.saturating_sub(2).saturating_mul(5) as u16;
            base_penetration.saturating_sub(falloff)
        }
        // HE tiene baja penetración pero no pierde energía cinética con la distancia
        AmmoType::HE => (base_penetration / 3).max(25),
    }
}

/// Resuelve un disparo de forma determinista usando el RNG del estado.
pub fn resolve_shot(
    attacker: &Tank,
    target: &Tank,
    target_terrain: Terrain,
    ammo: AmmoType,
    rng: &mut ChaCha8Rng,
) -> ShotOutcome {
    let distance = attacker.pos.distance(target.pos);
    let hit_zone = compute_hit_zone(attacker.pos, target.pos, target.hull_facing);
    let oblique = is_oblique_angle(attacker.pos, target.pos, target.hull_facing);
    let effective_armor = compute_effective_armor(target, hit_zone, target_terrain);

    let pen_base = penetration_at_distance(attacker.penetration, distance, ammo) as f64;
    let pen_roll: f64 = rng.gen_range(0.88..=1.12);
    let effective_penetration = (pen_base * pen_roll).round().max(1.0) as u16;

    match ammo {
        AmmoType::AP => {
            // Riesgo de rebote por ángulo oblicuo (22%) salvo sobrepenetración clara (> 1.4x blindaje)
            let overmatch = effective_penetration as f64 >= effective_armor as f64 * 1.4;
            let angle_ricochet = oblique && !overmatch && rng.gen_bool(0.22);

            if angle_ricochet {
                let message = format!(
                    "[AP] Rebote por ángulo oblicuo en {} ({} mm)",
                    target.name, effective_armor
                );
                return ShotOutcome {
                    ammo,
                    hit_zone,
                    effective_armor,
                    effective_penetration,
                    penetrated: false,
                    ricochet_by_angle: true,
                    damage: 0,
                    message,
                };
            }

            if effective_penetration >= effective_armor {
                let dmg_variance: i32 = rng.gen_range(-4..=5);
                let scaled =
                    (attacker.base_damage as f64 * hit_zone.damage_multiplier()).round() as i32;
                let damage = (scaled + dmg_variance).max(10);
                let message = format!(
                    "[AP] Impacto {} en {}: {} daño (pen {} vs {} mm)",
                    hit_zone.label_es(),
                    target.name,
                    damage,
                    effective_penetration,
                    effective_armor
                );
                ShotOutcome {
                    ammo,
                    hit_zone,
                    effective_armor,
                    effective_penetration,
                    penetrated: true,
                    ricochet_by_angle: false,
                    damage,
                    message,
                }
            } else {
                let message = format!(
                    "[AP] Rebote en blindaje {} de {} (pen {} vs {} mm)",
                    hit_zone.label_es(),
                    target.name,
                    effective_penetration,
                    effective_armor
                );
                ShotOutcome {
                    ammo,
                    hit_zone,
                    effective_armor,
                    effective_penetration,
                    penetrated: false,
                    ricochet_by_angle: false,
                    damage: 0,
                    message,
                }
            }
        }
        AmmoType::HE => {
            // HE: si penetra blindaje ligero hace daño alto; si no, causa daño garantizado por explosión
            if effective_penetration >= effective_armor {
                let dmg_variance: i32 = rng.gen_range(-3..=5);
                let damage = ((attacker.base_damage as f64 * 1.15).round() as i32 + dmg_variance)
                    .max(18);
                let message = format!(
                    "[HE] Explosión directa ({}) en {}: {} daño",
                    hit_zone.label_es(),
                    target.name,
                    damage
                );
                ShotOutcome {
                    ammo,
                    hit_zone,
                    effective_armor,
                    effective_penetration,
                    penetrated: true,
                    ricochet_by_angle: false,
                    damage,
                    message,
                }
            } else {
                // Daño por concusión/esquirlas (nunca rebota, pero es moderado contra blindaje grueso)
                let mitigation = (effective_armor as f64 / 35.0).clamp(1.0, 3.6);
                let splash = (attacker.base_damage as f64 * 0.65 / mitigation).round() as i32;
                let variance: i32 = rng.gen_range(-2..=3);
                let damage = (splash + variance).max(6);
                let message = format!(
                    "[HE] Impacto explosivo en {} ({} mm): {} daño por concusión",
                    target.name, effective_armor, damage
                );
                ShotOutcome {
                    ammo,
                    hit_zone,
                    effective_armor,
                    effective_penetration,
                    penetrated: true,
                    ricochet_by_angle: false,
                    damage,
                    message,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_directional_hit_zones() {
        let target = Hex::new(5, 5);
        let facing_east = 0;

        assert_eq!(
            compute_hit_zone(Hex::new(7, 5), target, facing_east),
            HitZone::Front
        );
        assert_eq!(
            compute_hit_zone(Hex::new(3, 5), target, facing_east),
            HitZone::Rear
        );
        assert_eq!(
            compute_hit_zone(Hex::new(5, 3), target, facing_east),
            HitZone::Side
        );
        assert_eq!(
            compute_hit_zone(Hex::new(5, 7), target, facing_east),
            HitZone::Side
        );
    }
}
