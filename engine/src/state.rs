use crate::combat::{
    compute_effective_armor, compute_hit_zone, is_oblique_angle, penetration_at_distance,
    resolve_shot, AmmoType, HitZone,
};
use crate::hex::Hex;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};

pub const MAP_WIDTH: i32 = 12;
pub const MAP_HEIGHT: i32 = 10;
pub const FIRE_AP_COST: u8 = 2;
pub const ROTATE_AP_COST: u8 = 1;
pub const SMOKE_AP_COST: u8 = 2;
pub const OVERWATCH_AP_COST: u8 = 2;
pub const SMOKE_RANGE: u32 = 3;
/// Duración en medios turnos (4 medios turnos = 2 turnos completos de ambos bandos).
pub const SMOKE_HALF_TURNS: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Terrain {
    Plains,
    Forest,
    Hill,
    Water,
}

impl Terrain {
    pub fn move_cost(self) -> Option<u8> {
        match self {
            Terrain::Plains => Some(1),
            Terrain::Forest => Some(2),
            Terrain::Hill => Some(2),
            Terrain::Water => None,
        }
    }

    pub fn cover_bonus(self) -> u16 {
        match self {
            Terrain::Forest => 15,
            Terrain::Hill => 10,
            Terrain::Plains | Terrain::Water => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Faction {
    Allies,
    Axis,
}

impl Faction {
    pub fn opposite(self) -> Self {
        match self {
            Faction::Allies => Faction::Axis,
            Faction::Axis => Faction::Allies,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitClass {
    Medium,
    Heavy,
    Scout,
    TankDestroyer,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tank {
    pub id: u32,
    pub name: String,
    pub faction: Faction,
    pub unit_class: UnitClass,
    pub has_turret: bool,
    pub pos: Hex,
    pub hull_facing: u8,
    pub turret_facing: u8,
    pub hp: i32,
    pub max_hp: i32,
    pub ap: u8,
    pub max_ap: u8,
    /// [Frontal, Lateral, Trasero] en mm
    pub armor: [u16; 3],
    pub penetration: u16,
    pub attack_range: u32,
    pub vision_range: u32,
    pub base_damage: i32,
    pub smoke_charges: u8,
    pub overwatch: bool,
}

impl Tank {
    pub fn is_alive(&self) -> bool {
        self.hp > 0
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TileSnapshot {
    pub q: i32,
    pub r: i32,
    pub terrain: Terrain,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SmokeCloud {
    pub pos: Hex,
    /// Medios turnos restantes (se muestra como ceil(half_turns / 2) turnos completos).
    pub half_turns_left: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GameSnapshot {
    pub width: i32,
    pub height: i32,
    pub turn: u32,
    pub active_faction: Faction,
    pub winner: Option<Faction>,
    pub tiles: Vec<TileSnapshot>,
    pub visible_hexes: Vec<Hex>,
    pub smokes: Vec<SmokeCloud>,
    pub units: Vec<Tank>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiStateDto {
    pub width: i32,
    pub height: i32,
    pub turn: u32,
    pub active_faction: Faction,
    pub winner: Option<Faction>,
    pub tiles: Vec<TileSnapshot>,
    pub smokes: Vec<SmokeCloud>,
    pub units: Vec<Tank>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ReachableHex {
    pub q: i32,
    pub r: i32,
    pub cost: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AttackTargetInfo {
    pub unit_id: u32,
    pub q: i32,
    pub r: i32,
    pub distance: u32,
    pub hit_zone: HitZone,
    pub effective_armor: u16,
    pub estimated_penetration: u16,
    pub pen_chance_pct: u8,
    pub oblique: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum GameEvent {
    UnitMoved {
        unit_id: u32,
        path: Vec<Hex>,
        hull_facing: u8,
        ap_left: u8,
    },
    HullRotated {
        unit_id: u32,
        hull_facing: u8,
        ap_left: u8,
    },
    SmokeDeployed {
        unit_id: u32,
        unit_name: String,
        from: Hex,
        to: Hex,
        half_turns_left: u8,
        smoke_charges_left: u8,
    },
    OverwatchSet {
        unit_id: u32,
        unit_name: String,
        ap_left: u8,
    },
    OverwatchTriggered {
        attacker_id: u32,
        attacker_name: String,
        target_id: u32,
    },
    ShotFired {
        attacker_id: u32,
        target_id: u32,
        ammo: AmmoType,
        from: Hex,
        to: Hex,
        hit_zone: HitZone,
        effective_armor: u16,
        effective_penetration: u16,
        penetrated: bool,
        ricochet_by_angle: bool,
        damage: i32,
        target_hp_after: i32,
        attacker_turret_facing: u8,
        message: String,
    },
    UnitDestroyed {
        unit_id: u32,
        pos: Hex,
        name: String,
    },
    TurnChanged {
        turn: u32,
        active_faction: Faction,
    },
    GameOver {
        winner: Faction,
    },
}

#[derive(Copy, Clone, Eq, PartialEq)]
struct PathNode {
    cost: u8,
    hex: Hex,
}

impl Ord for PathNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other.cost.cmp(&self.cost)
    }
}

impl PartialOrd for PathNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub struct GameState {
    pub width: i32,
    pub height: i32,
    pub tiles: HashMap<Hex, Terrain>,
    pub tile_order: Vec<Hex>,
    pub smokes: Vec<SmokeCloud>,
    pub units: Vec<Tank>,
    pub turn: u32,
    pub active_faction: Faction,
    pub winner: Option<Faction>,
    pub rng: ChaCha8Rng,
}

impl GameState {
    pub fn new(seed: u64) -> Self {
        Self::new_with_scenario(seed, 0)
    }

    pub fn new_with_scenario(seed: u64, scenario: u8) -> Self {
        let mut tiles = HashMap::new();
        let mut tile_order = Vec::with_capacity((MAP_WIDTH * MAP_HEIGHT) as usize);

        for row in 0..MAP_HEIGHT {
            for col in 0..MAP_WIDTH {
                let hex = Hex::from_offset(col, row);
                let terrain = scenario_terrain(scenario, col, row);
                tiles.insert(hex, terrain);
                tile_order.push(hex);
            }
        }

        let units = vec![
            // Aliados (flanco izquierdo, mirando al Este = 0)
            Tank {
                id: 1,
                name: "M4 Sherman".to_string(),
                faction: Faction::Allies,
                unit_class: UnitClass::Medium,
                has_turret: true,
                pos: Hex::from_offset(1, 1),
                hull_facing: 0,
                turret_facing: 0,
                hp: 100,
                max_hp: 100,
                ap: 4,
                max_ap: 4,
                armor: [76, 38, 38],
                penetration: 108,
                attack_range: 4,
                vision_range: 5,
                base_damage: 35,
                smoke_charges: 2,
                overwatch: false,
            },
            Tank {
                id: 2,
                name: "M4A3E8 Easy Eight".to_string(),
                faction: Faction::Allies,
                unit_class: UnitClass::Medium,
                has_turret: true,
                pos: Hex::from_offset(1, 4),
                hull_facing: 0,
                turret_facing: 0,
                hp: 105,
                max_hp: 105,
                ap: 4,
                max_ap: 4,
                armor: [82, 45, 38],
                penetration: 125,
                attack_range: 5,
                vision_range: 5,
                base_damage: 40,
                smoke_charges: 2,
                overwatch: false,
            },
            Tank {
                id: 3,
                name: "M3 Stuart".to_string(),
                faction: Faction::Allies,
                unit_class: UnitClass::Scout,
                has_turret: true,
                pos: Hex::from_offset(2, 6),
                hull_facing: 0,
                turret_facing: 0,
                hp: 65,
                max_hp: 65,
                ap: 6,
                max_ap: 6,
                armor: [42, 25, 20],
                penetration: 78,
                attack_range: 4,
                vision_range: 7,
                base_damage: 24,
                smoke_charges: 3,
                overwatch: false,
            },
            Tank {
                id: 4,
                name: "M36 Jackson".to_string(),
                faction: Faction::Allies,
                unit_class: UnitClass::TankDestroyer,
                has_turret: true,
                pos: Hex::from_offset(1, 8),
                hull_facing: 0,
                turret_facing: 0,
                hp: 85,
                max_hp: 85,
                ap: 4,
                max_ap: 4,
                armor: [55, 28, 22],
                penetration: 142,
                attack_range: 6,
                vision_range: 5,
                base_damage: 46,
                smoke_charges: 2,
                overwatch: false,
            },
            // Eje (flanco derecho, mirando al Oeste = 3)
            Tank {
                id: 5,
                name: "Panzer IV Ausf. H".to_string(),
                faction: Faction::Axis,
                unit_class: UnitClass::Medium,
                has_turret: true,
                pos: Hex::from_offset(10, 1),
                hull_facing: 3,
                turret_facing: 3,
                hp: 95,
                max_hp: 95,
                ap: 4,
                max_ap: 4,
                armor: [80, 35, 25],
                penetration: 115,
                attack_range: 4,
                vision_range: 5,
                base_damage: 36,
                smoke_charges: 2,
                overwatch: false,
            },
            Tank {
                id: 6,
                name: "Tiger I Ausf. E".to_string(),
                faction: Faction::Axis,
                unit_class: UnitClass::Heavy,
                has_turret: true,
                pos: Hex::from_offset(10, 4),
                hull_facing: 3,
                turret_facing: 3,
                hp: 140,
                max_hp: 140,
                ap: 3,
                max_ap: 3,
                armor: [110, 80, 60],
                penetration: 145,
                attack_range: 5,
                vision_range: 5,
                base_damage: 48,
                smoke_charges: 2,
                overwatch: false,
            },
            Tank {
                id: 7,
                name: "Sd.Kfz. 222".to_string(),
                faction: Faction::Axis,
                unit_class: UnitClass::Scout,
                has_turret: true,
                pos: Hex::from_offset(9, 6),
                hull_facing: 3,
                turret_facing: 3,
                hp: 60,
                max_hp: 60,
                ap: 6,
                max_ap: 6,
                armor: [32, 18, 15],
                penetration: 72,
                attack_range: 4,
                vision_range: 7,
                base_damage: 22,
                smoke_charges: 3,
                overwatch: false,
            },
            Tank {
                id: 8,
                name: "StuG III Ausf. G".to_string(),
                faction: Faction::Axis,
                unit_class: UnitClass::TankDestroyer,
                has_turret: false,
                pos: Hex::from_offset(10, 8),
                hull_facing: 3,
                turret_facing: 3,
                hp: 95,
                max_hp: 95,
                ap: 4,
                max_ap: 4,
                armor: [95, 35, 25],
                penetration: 132,
                attack_range: 5,
                vision_range: 5,
                base_damage: 42,
                smoke_charges: 2,
                overwatch: false,
            },
        ];

        Self {
            width: MAP_WIDTH,
            height: MAP_HEIGHT,
            tiles,
            tile_order,
            smokes: Vec::new(),
            units,
            turn: 1,
            active_faction: Faction::Allies,
            winner: None,
            rng: ChaCha8Rng::seed_from_u64(seed),
        }
    }

    pub fn has_smoke_at(&self, hex: Hex) -> bool {
        self.smokes.iter().any(|s| s.pos == hex && s.half_turns_left > 0)
    }

    /// Comprueba si existe Línea de Visión (LoS) limpia entre `from` y `to`.
    /// - Los hexágonos intermedios de Bosque o Humo siempre bloquean LoS.
    /// - El Humo en el origen o destino también bloquea LoS salvo a quemarropa (distancia <= 1).
    /// - Los hexágonos intermedios de Colina bloquean LoS salvo que origen o destino estén en Colina.
    pub fn has_line_of_sight(&self, from: Hex, to: Hex) -> bool {
        let dist = from.distance(to);
        if dist <= 1 {
            return true;
        }
        if self.has_smoke_at(from) || self.has_smoke_at(to) {
            return false;
        }
        let line = from.line_to(to);
        let from_on_hill = self.tiles.get(&from) == Some(&Terrain::Hill);
        let to_on_hill = self.tiles.get(&to) == Some(&Terrain::Hill);

        for &hex in &line[1..line.len() - 1] {
            if self.has_smoke_at(hex) {
                return false;
            }
            match self.tiles.get(&hex) {
                Some(Terrain::Forest) => return false,
                Some(Terrain::Hill) if !from_on_hill && !to_on_hill => return false,
                _ => {}
            }
        }
        true
    }

    /// Devuelve el conjunto de hexágonos visibles por la facción dada (Niebla de Guerra).
    pub fn compute_visible_hexes(&self, faction: Faction) -> HashSet<Hex> {
        let mut visible = HashSet::new();
        for unit in &self.units {
            if !unit.is_alive() || unit.faction != faction {
                continue;
            }
            let hill_bonus = if self.tiles.get(&unit.pos) == Some(&Terrain::Hill) {
                1
            } else {
                0
            };
            let range = unit.vision_range + hill_bonus;
            for &hex in &self.tile_order {
                if unit.pos.distance(hex) <= range && self.has_line_of_sight(unit.pos, hex) {
                    visible.insert(hex);
                }
            }
        }
        visible
    }

    pub fn snapshot(&self) -> GameSnapshot {
        self.snapshot_for(self.active_faction)
    }

    /// Genera un snapshot desde el punto de vista de `viewer_faction` (Niebla de Guerra).
    pub fn snapshot_for(&self, viewer_faction: Faction) -> GameSnapshot {
        let tiles = self
            .tile_order
            .iter()
            .map(|&hex| TileSnapshot {
                q: hex.q,
                r: hex.r,
                terrain: self.tiles[&hex],
            })
            .collect();

        // Si ya hay ganador, revelar todo el tablero
        let visible_set = if self.winner.is_some() {
            self.tile_order.iter().copied().collect::<HashSet<Hex>>()
        } else {
            self.compute_visible_hexes(viewer_faction)
        };

        // Ocultar unidades enemigas vivas fuera de la Niebla de Guerra del observador
        let units = self
            .units
            .iter()
            .filter(|u| {
                u.faction == viewer_faction || !u.is_alive() || visible_set.contains(&u.pos)
            })
            .cloned()
            .collect();

        let visible_hexes = visible_set.into_iter().collect();

        GameSnapshot {
            width: self.width,
            height: self.height,
            turn: self.turn,
            active_faction: self.active_faction,
            winner: self.winner,
            tiles,
            visible_hexes,
            smokes: self.smokes.clone(),
            units,
        }
    }

    /// Exporta el estado completo para que el Web Worker de IA pueda evaluarlo.
    pub fn export_ai_state(&self) -> AiStateDto {
        let tiles = self
            .tile_order
            .iter()
            .map(|&hex| TileSnapshot {
                q: hex.q,
                r: hex.r,
                terrain: self.tiles[&hex],
            })
            .collect();

        AiStateDto {
            width: self.width,
            height: self.height,
            turn: self.turn,
            active_faction: self.active_faction,
            winner: self.winner,
            tiles,
            smokes: self.smokes.clone(),
            units: self.units.clone(),
        }
    }

    /// Reconstruye un `GameState` temporal dentro del Web Worker de IA a partir de `AiStateDto`.
    pub fn from_ai_state(dto: AiStateDto, seed: u64) -> Self {
        let mut tiles = HashMap::with_capacity(dto.tiles.len());
        let mut tile_order = Vec::with_capacity(dto.tiles.len());
        for t in dto.tiles {
            let h = Hex::new(t.q, t.r);
            tiles.insert(h, t.terrain);
            tile_order.push(h);
        }
        Self {
            width: dto.width,
            height: dto.height,
            tiles,
            tile_order,
            smokes: dto.smokes,
            units: dto.units,
            turn: dto.turn,
            active_faction: dto.active_faction,
            winner: dto.winner,
            rng: ChaCha8Rng::seed_from_u64(seed),
        }
    }

    fn is_occupied_by_other(&self, hex: Hex, moving_unit_id: u32) -> bool {
        self.units
            .iter()
            .any(|u| u.is_alive() && u.id != moving_unit_id && u.pos == hex)
    }

    /// Calcula mapa de distancias mínimas (Dijkstra) y predecesores para una unidad.
    fn dijkstra(&self, unit: &Tank) -> (HashMap<Hex, u8>, HashMap<Hex, Hex>) {
        let mut costs: HashMap<Hex, u8> = HashMap::new();
        let mut prev: HashMap<Hex, Hex> = HashMap::new();
        let mut heap = BinaryHeap::new();

        costs.insert(unit.pos, 0);
        heap.push(PathNode {
            cost: 0,
            hex: unit.pos,
        });

        while let Some(PathNode { cost, hex }) = heap.pop() {
            if cost > *costs.get(&hex).unwrap_or(&u8::MAX) {
                continue;
            }
            for neighbor in hex.neighbors() {
                let Some(&terrain) = self.tiles.get(&neighbor) else {
                    continue;
                };
                let Some(step_cost) = terrain.move_cost() else {
                    continue;
                };
                if self.is_occupied_by_other(neighbor, unit.id) {
                    continue;
                }
                let next_cost = cost.saturating_add(step_cost);
                if next_cost <= unit.ap && next_cost < *costs.get(&neighbor).unwrap_or(&u8::MAX) {
                    costs.insert(neighbor, next_cost);
                    prev.insert(neighbor, hex);
                    heap.push(PathNode {
                        cost: next_cost,
                        hex: neighbor,
                    });
                }
            }
        }

        (costs, prev)
    }

    pub fn get_reachable_hexes(&self, unit_id: u32) -> Vec<ReachableHex> {
        if self.winner.is_some() {
            return Vec::new();
        }
        let Some(unit) = self.units.iter().find(|u| u.id == unit_id && u.is_alive()) else {
            return Vec::new();
        };
        if unit.faction != self.active_faction || unit.ap == 0 {
            return Vec::new();
        }

        let (costs, _) = self.dijkstra(unit);
        costs
            .into_iter()
            .filter(|(hex, cost)| *hex != unit.pos && *cost > 0)
            .map(|(hex, cost)| ReachableHex {
                q: hex.q,
                r: hex.r,
                cost,
            })
            .collect()
    }

    pub fn get_attackable_units(&self, unit_id: u32) -> Vec<AttackTargetInfo> {
        if self.winner.is_some() {
            return Vec::new();
        }
        let Some(attacker) = self.units.iter().find(|u| u.id == unit_id && u.is_alive()) else {
            return Vec::new();
        };
        if attacker.faction != self.active_faction || attacker.ap < FIRE_AP_COST {
            return Vec::new();
        }

        let visible = self.compute_visible_hexes(self.active_faction);

        self.units
            .iter()
            .filter(|t| t.is_alive() && t.faction != attacker.faction)
            .filter_map(|target| {
                let dist = attacker.pos.distance(target.pos);
                if dist == 0 || dist > attacker.attack_range {
                    return None;
                }
                if !visible.contains(&target.pos) || !self.has_line_of_sight(attacker.pos, target.pos)
                {
                    return None;
                }
                let terrain = self.tiles.get(&target.pos).copied().unwrap_or(Terrain::Plains);
                let hit_zone = compute_hit_zone(attacker.pos, target.pos, target.hull_facing);
                let effective_armor = compute_effective_armor(target, hit_zone, terrain);
                let oblique = is_oblique_angle(attacker.pos, target.pos, target.hull_facing);
                let estimated_penetration =
                    penetration_at_distance(attacker.penetration, dist, AmmoType::AP);
                let pen_chance_pct =
                    estimate_ap_pen_chance(estimated_penetration, effective_armor, oblique);
                Some(AttackTargetInfo {
                    unit_id: target.id,
                    q: target.pos.q,
                    r: target.pos.r,
                    distance: dist,
                    hit_zone,
                    effective_armor,
                    estimated_penetration,
                    pen_chance_pct,
                    oblique,
                })
            })
            .collect()
    }

    pub fn move_unit(&mut self, unit_id: u32, target: Hex) -> Vec<GameEvent> {
        if self.winner.is_some() {
            return Vec::new();
        }
        let Some(unit_idx) = self
            .units
            .iter()
            .position(|u| u.id == unit_id && u.is_alive() && u.faction == self.active_faction)
        else {
            return Vec::new();
        };

        let unit_clone = self.units[unit_idx].clone();
        if target == unit_clone.pos {
            return Vec::new();
        }

        let (costs, prev) = self.dijkstra(&unit_clone);
        let Some(&_total_cost) = costs.get(&target) else {
            return Vec::new();
        };

        // Reconstruir camino desde el origen hasta el destino y verificar Emboscadas (Overwatch) paso a paso
        let mut full_path = Vec::new();
        let mut curr = target;
        full_path.push(curr);
        while let Some(&p) = prev.get(&curr) {
            full_path.push(p);
            curr = p;
        }
        full_path.reverse();

        let mut actual_path = vec![full_path[0]];
        let mut spent_ap: u8 = 0;
        let mut new_facing = unit_clone.hull_facing;
        let mut ambush_events: Vec<GameEvent> = Vec::new();
        let mut destroyed_in_transit = false;

        for step in full_path.windows(2) {
            let from_h = step[0];
            let to_h = step[1];
            let step_cost = self
                .tiles
                .get(&to_h)
                .and_then(|t| t.move_cost())
                .unwrap_or(1);
            spent_ap = spent_ap.saturating_add(step_cost);
            new_facing = from_h.direction_to(to_h);
            actual_path.push(to_h);

            // Actualizar posición intermedia para evaluar Emboscadas rivales
            {
                let u = &mut self.units[unit_idx];
                u.pos = to_h;
                u.hull_facing = new_facing;
                u.turret_facing = new_facing;
                u.overwatch = false;
            }

            // Buscar tanques enemigos en Overwatch con rango y LoS hacia `to_h`
            let ambushers: Vec<u32> = self
                .units
                .iter()
                .filter(|e| {
                    e.is_alive()
                        && e.overwatch
                        && e.faction != unit_clone.faction
                        && e.pos.distance(to_h) > 0
                        && e.pos.distance(to_h) <= e.attack_range
                        && self.has_line_of_sight(e.pos, to_h)
                })
                .map(|e| e.id)
                .collect();

            for ambusher_id in ambushers {
                if !self.units[unit_idx].is_alive() {
                    destroyed_in_transit = true;
                    break;
                }
                let Some(amb_idx) = self.units.iter().position(|e| e.id == ambusher_id) else {
                    continue;
                };
                self.units[amb_idx].overwatch = false;
                let ambusher = self.units[amb_idx].clone();
                let victim = self.units[unit_idx].clone();

                let turret_dir = ambusher.pos.direction_to(victim.pos);
                self.units[amb_idx].turret_facing = turret_dir;
                if !ambusher.has_turret {
                    self.units[amb_idx].hull_facing = turret_dir;
                }

                let target_terrain = self
                    .tiles
                    .get(&victim.pos)
                    .copied()
                    .unwrap_or(Terrain::Plains);
                let outcome = resolve_shot(
                    &ambusher,
                    &victim,
                    target_terrain,
                    AmmoType::AP,
                    &mut self.rng,
                );
                let new_hp = (self.units[unit_idx].hp - outcome.damage).max(0);
                self.units[unit_idx].hp = new_hp;

                ambush_events.push(GameEvent::OverwatchTriggered {
                    attacker_id: ambusher.id,
                    attacker_name: ambusher.name.clone(),
                    target_id: victim.id,
                });
                ambush_events.push(GameEvent::ShotFired {
                    attacker_id: ambusher.id,
                    target_id: victim.id,
                    ammo: outcome.ammo,
                    from: ambusher.pos,
                    to: victim.pos,
                    hit_zone: outcome.hit_zone,
                    effective_armor: outcome.effective_armor,
                    effective_penetration: outcome.effective_penetration,
                    penetrated: outcome.penetrated,
                    ricochet_by_angle: outcome.ricochet_by_angle,
                    damage: outcome.damage,
                    target_hp_after: new_hp,
                    attacker_turret_facing: turret_dir,
                    message: format!("¡EMBOSCADA! {}", outcome.message),
                });

                if new_hp == 0 {
                    destroyed_in_transit = true;
                    ambush_events.push(GameEvent::UnitDestroyed {
                        unit_id: victim.id,
                        pos: victim.pos,
                        name: victim.name.clone(),
                    });
                    let any_mover_faction_alive = self
                        .units
                        .iter()
                        .any(|u| u.faction == unit_clone.faction && u.is_alive());
                    if !any_mover_faction_alive {
                        self.winner = Some(ambusher.faction);
                        ambush_events.push(GameEvent::GameOver {
                            winner: ambusher.faction,
                        });
                    }
                    break;
                }
            }

            if destroyed_in_transit || !ambush_events.is_empty() {
                break;
            }
        }

        let unit = &mut self.units[unit_idx];
        unit.ap = unit.ap.saturating_sub(spent_ap);

        let mut events = vec![GameEvent::UnitMoved {
            unit_id,
            path: actual_path,
            hull_facing: new_facing,
            ap_left: unit.ap,
        }];
        events.extend(ambush_events);
        events
    }

    /// Pone un tanque en modo Emboscada (Overwatch) por 2 AP: disparará automáticamente
    /// durante el turno enemigo si un rival entra en su rango y Línea de Visión.
    pub fn set_overwatch(&mut self, unit_id: u32) -> Vec<GameEvent> {
        if self.winner.is_some() {
            return Vec::new();
        }
        let Some(unit) = self.units.iter_mut().find(|u| {
            u.id == unit_id
                && u.is_alive()
                && u.faction == self.active_faction
                && u.ap >= OVERWATCH_AP_COST
                && !u.overwatch
        }) else {
            return Vec::new();
        };

        unit.overwatch = true;
        unit.ap = unit.ap.saturating_sub(OVERWATCH_AP_COST);

        vec![GameEvent::OverwatchSet {
            unit_id,
            unit_name: unit.name.clone(),
            ap_left: unit.ap,
        }]
    }

    /// Rota el chasis de un tanque un paso (+1 antihorario o -1 horario) por 1 AP
    /// para orientar el blindaje frontal sin desplazarse.
    pub fn rotate_hull(&mut self, unit_id: u32, delta: i8) -> Vec<GameEvent> {
        if self.winner.is_some() {
            return Vec::new();
        }
        let Some(unit) = self.units.iter_mut().find(|u| {
            u.id == unit_id
                && u.is_alive()
                && u.faction == self.active_faction
                && u.ap >= ROTATE_AP_COST
        }) else {
            return Vec::new();
        };

        let step = if delta >= 0 { 1i8 } else { -1i8 };
        unit.hull_facing = (unit.hull_facing as i8 + step).rem_euclid(6) as u8;
        unit.ap = unit.ap.saturating_sub(ROTATE_AP_COST);

        vec![GameEvent::HullRotated {
            unit_id,
            hull_facing: unit.hull_facing,
            ap_left: unit.ap,
        }]
    }

    /// Devuelve los hexágonos válidos donde la unidad puede lanzar una granada de humo (alcance 3).
    pub fn get_smoke_hexes(&self, unit_id: u32) -> Vec<Hex> {
        if self.winner.is_some() {
            return Vec::new();
        }
        let Some(unit) = self.units.iter().find(|u| u.id == unit_id && u.is_alive()) else {
            return Vec::new();
        };
        if unit.faction != self.active_faction || unit.ap < SMOKE_AP_COST || unit.smoke_charges == 0
        {
            return Vec::new();
        }
        self.tile_order
            .iter()
            .copied()
            .filter(|&hex| unit.pos.distance(hex) <= SMOKE_RANGE)
            .collect()
    }

    /// Lanza una granada de humo en `target` (coste 2 AP, bloquea LoS durante 2 turnos completos).
    pub fn deploy_smoke(&mut self, unit_id: u32, target: Hex) -> Vec<GameEvent> {
        if self.winner.is_some() || !self.tiles.contains_key(&target) {
            return Vec::new();
        }
        let Some(unit_idx) = self.units.iter().position(|u| {
            u.id == unit_id
                && u.is_alive()
                && u.faction == self.active_faction
                && u.ap >= SMOKE_AP_COST
                && u.smoke_charges > 0
        }) else {
            return Vec::new();
        };

        let from = self.units[unit_idx].pos;
        if from.distance(target) > SMOKE_RANGE {
            return Vec::new();
        }

        if target != from {
            self.units[unit_idx].turret_facing = from.direction_to(target);
        }
        self.units[unit_idx].ap = self.units[unit_idx].ap.saturating_sub(SMOKE_AP_COST);
        self.units[unit_idx].smoke_charges = self.units[unit_idx].smoke_charges.saturating_sub(1);
        let unit_name = self.units[unit_idx].name.clone();
        let smoke_charges_left = self.units[unit_idx].smoke_charges;

        if let Some(existing) = self.smokes.iter_mut().find(|s| s.pos == target) {
            existing.half_turns_left = SMOKE_HALF_TURNS;
        } else {
            self.smokes.push(SmokeCloud {
                pos: target,
                half_turns_left: SMOKE_HALF_TURNS,
            });
        }

        vec![GameEvent::SmokeDeployed {
            unit_id,
            unit_name,
            from,
            to: target,
            half_turns_left: SMOKE_HALF_TURNS,
            smoke_charges_left,
        }]
    }

    pub fn fire_at(&mut self, attacker_id: u32, target_id: u32, ammo: AmmoType) -> Vec<GameEvent> {
        if self.winner.is_some() {
            return Vec::new();
        }
        let Some(attacker_idx) = self.units.iter().position(|u| {
            u.id == attacker_id && u.is_alive() && u.faction == self.active_faction
        }) else {
            return Vec::new();
        };
        let Some(target_idx) = self.units.iter().position(|u| {
            u.id == target_id && u.is_alive() && u.faction != self.active_faction
        }) else {
            return Vec::new();
        };

        let attacker = self.units[attacker_idx].clone();
        let target = self.units[target_idx].clone();

        if attacker.ap < FIRE_AP_COST {
            return Vec::new();
        }
        let dist = attacker.pos.distance(target.pos);
        if dist == 0 || dist > attacker.attack_range {
            return Vec::new();
        }
        if !self.has_line_of_sight(attacker.pos, target.pos) {
            return Vec::new();
        }

        let target_terrain = self
            .tiles
            .get(&target.pos)
            .copied()
            .unwrap_or(Terrain::Plains);
        let outcome = resolve_shot(&attacker, &target, target_terrain, ammo, &mut self.rng);

        let turret_dir = attacker.pos.direction_to(target.pos);
        self.units[attacker_idx].turret_facing = turret_dir;
        if !attacker.has_turret {
            self.units[attacker_idx].hull_facing = turret_dir;
        }
        self.units[attacker_idx].ap = self.units[attacker_idx].ap.saturating_sub(FIRE_AP_COST);

        let new_hp = (self.units[target_idx].hp - outcome.damage).max(0);
        self.units[target_idx].hp = new_hp;

        let mut events = vec![GameEvent::ShotFired {
            attacker_id,
            target_id,
            ammo: outcome.ammo,
            from: attacker.pos,
            to: target.pos,
            hit_zone: outcome.hit_zone,
            effective_armor: outcome.effective_armor,
            effective_penetration: outcome.effective_penetration,
            penetrated: outcome.penetrated,
            ricochet_by_angle: outcome.ricochet_by_angle,
            damage: outcome.damage,
            target_hp_after: new_hp,
            attacker_turret_facing: turret_dir,
            message: outcome.message,
        }];

        if new_hp == 0 {
            events.push(GameEvent::UnitDestroyed {
                unit_id: target.id,
                pos: target.pos,
                name: target.name.clone(),
            });

            let enemy_faction = self.active_faction.opposite();
            let any_enemy_alive = self
                .units
                .iter()
                .any(|u| u.faction == enemy_faction && u.is_alive());
            if !any_enemy_alive {
                self.winner = Some(self.active_faction);
                events.push(GameEvent::GameOver {
                    winner: self.active_faction,
                });
            }
        }

        events
    }

    pub fn end_turn(&mut self) -> Vec<GameEvent> {
        if self.winner.is_some() {
            return Vec::new();
        }

        let next_faction = self.active_faction.opposite();
        if next_faction == Faction::Allies {
            self.turn += 1;
        }
        self.active_faction = next_faction;

        for unit in &mut self.units {
            if unit.is_alive() && unit.faction == self.active_faction {
                unit.ap = unit.max_ap;
                unit.overwatch = false;
            }
        }

        // Reducir duración de las nubes de humo activas (1 medio turno por cambio de facción)
        for smoke in &mut self.smokes {
            smoke.half_turns_left = smoke.half_turns_left.saturating_sub(1);
        }
        self.smokes.retain(|s| s.half_turns_left > 0);

        vec![GameEvent::TurnChanged {
            turn: self.turn,
            active_faction: self.active_faction,
        }]
    }
}

/// Estima el porcentaje de penetración de un proyectil AP considerando la dispersión ±12%
/// y el 22% de riesgo de rebote en ángulos oblicuos (salvo sobrepenetración >= 1.4x).
fn estimate_ap_pen_chance(est_pen: u16, eff_armor: u16, oblique: bool) -> u8 {
    let min_pen = est_pen as f64 * 0.88;
    let max_pen = est_pen as f64 * 1.12;
    let armor = eff_armor as f64;
    let raw_prob = if armor <= min_pen {
        1.0
    } else if armor >= max_pen {
        0.0
    } else {
        (max_pen - armor) / (max_pen - min_pen)
    };
    let overmatch = est_pen as f64 >= armor * 1.4;
    let adjusted = if oblique && !overmatch {
        raw_prob * 0.78
    } else {
        raw_prob
    };
    (adjusted * 100.0).round().clamp(0.0, 100.0) as u8
}

/// Mapas tácticos 12x10 por escenario:
/// 0 = Bocage de Normandía (equilibrado)
/// 1 = Paso de Kursk (llanura abierta con cresta central de colinas)
/// 2 = Cruce del Río (río central con dos vados y bosques de emboscada)
fn scenario_terrain(scenario: u8, col: i32, row: i32) -> Terrain {
    match scenario {
        1 => match (col, row) {
            // Cresta central de colinas en Kursk
            (5, 2) | (6, 2) | (5, 3) | (6, 3) | (5, 6) | (6, 6) | (5, 7) | (6, 7) => Terrain::Hill,
            (4, 4) | (7, 5) => Terrain::Hill,
            // Pequeños bosques en los flancos
            (3, 0) | (8, 0) | (3, 9) | (8, 9) => Terrain::Forest,
            _ => Terrain::Plains,
        },
        2 => match (col, row) {
            // Río vertical con dos vados transitables en filas 2 y 7
            (5, r) | (6, r) if r != 2 && r != 7 => Terrain::Water,
            // Bosques vigilando los vados
            (4, 1) | (4, 3) | (7, 1) | (7, 3) => Terrain::Forest,
            (4, 6) | (4, 8) | (7, 6) | (7, 8) => Terrain::Forest,
            // Colinas de apoyo artillero
            (3, 4) | (3, 5) | (8, 4) | (8, 5) => Terrain::Hill,
            _ => Terrain::Plains,
        },
        _ => match (col, row) {
            (5, 4) | (6, 4) | (6, 5) => Terrain::Water,
            (5, 9) | (6, 9) => Terrain::Water,
            (5, 2) | (6, 2) | (5, 3) => Terrain::Hill,
            (4, 6) | (5, 6) | (7, 6) => Terrain::Hill,
            (3, 1) | (4, 1) | (3, 2) => Terrain::Forest,
            (8, 1) | (7, 2) | (8, 2) => Terrain::Forest,
            (3, 7) | (4, 7) | (3, 8) => Terrain::Forest,
            (8, 7) | (8, 8) | (7, 8) => Terrain::Forest,
            (4, 4) | (7, 4) => Terrain::Forest,
            _ => Terrain::Plains,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_movement_and_ap() {
        let mut state = GameState::new(42);
        let reachable = state.get_reachable_hexes(1);
        assert!(!reachable.is_empty());

        let dest = reachable[0];
        let events = state.move_unit(1, Hex::new(dest.q, dest.r));
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], GameEvent::UnitMoved { .. }));
    }

    #[test]
    fn test_deterministic_combat_and_he() {
        let mut s1 = GameState::new(12345);
        let mut s2 = GameState::new(12345);
        // Colocar atacante (id 1) en campo abierto frente al Tiger I (id 6 en col 10, row 4)
        s1.units[0].pos = Hex::from_offset(8, 4);
        s2.units[0].pos = Hex::from_offset(8, 4);

        let e1 = s1.fire_at(1, 6, AmmoType::AP);
        let e2 = s2.fire_at(1, 6, AmmoType::AP);
        assert_eq!(format!("{:?}", e1), format!("{:?}", e2));

        // HE siempre inflige daño incluso al blindaje frontal del Tiger I
        let he_events = s1.fire_at(1, 6, AmmoType::HE);
        assert!(!he_events.is_empty());
        if let GameEvent::ShotFired { damage, .. } = &he_events[0] {
            assert!(*damage > 0);
        } else {
            panic!("Se esperaba ShotFired");
        }
    }

    #[test]
    fn test_overwatch_ambush_triggers_on_enemy_move() {
        let mut state = GameState::new(99);
        // Poner al M4A3E8 (id 2) en el centro en Overwatch
        state.units[1].pos = Hex::from_offset(5, 5);
        let ow = state.set_overwatch(2);
        assert_eq!(ow.len(), 1);

        // Pasar turno al Eje y mover el Panzer IV (id 5) dentro del alcance/LoS del M4A3E8
        state.end_turn();
        state.units[4].pos = Hex::from_offset(9, 5);
        let evs = state.move_unit(5, Hex::from_offset(7, 5));
        assert!(
            evs.iter()
                .any(|e| matches!(e, GameEvent::OverwatchTriggered { .. })),
            "La emboscada debe dispararse cuando el enemigo entra en rango"
        );
    }

    #[test]
    fn test_forest_blocks_line_of_sight() {
        let state = GameState::new(42);
        // (3, 2) es Forest; disparar desde (2, 2) hasta (4, 2) atraviesa (3, 2)
        let from = Hex::from_offset(2, 2);
        let to = Hex::from_offset(4, 2);
        assert!(!state.has_line_of_sight(from, to));
        // Pero ver dentro del propio bosque adyacente sí funciona
        assert!(state.has_line_of_sight(from, Hex::from_offset(3, 2)));
    }

    #[test]
    fn test_smoke_blocks_los_and_expires_after_two_full_turns() {
        let mut state = GameState::new(42);
        let from = Hex::from_offset(1, 4);
        let smoke_hex = Hex::from_offset(2, 4);
        let target = Hex::from_offset(4, 4);

        assert!(state.has_line_of_sight(from, target));
        let evs = state.deploy_smoke(2, smoke_hex);
        assert_eq!(evs.len(), 1);
        assert!(!state.has_line_of_sight(from, target));

        // 4 cambios de turno (= 2 turnos completos) disipan el humo
        for _ in 0..3 {
            state.end_turn();
            assert!(!state.has_line_of_sight(from, target));
        }
        state.end_turn();
        assert!(state.has_line_of_sight(from, target));
    }
}
