mod ai;
mod combat;
mod hex;
mod state;

use combat::AmmoType;
use hex::Hex;
use serde::Serialize;
use state::{AiStateDto, Faction, GameState};
use wasm_bindgen::prelude::*;

fn to_js<T: Serialize>(value: &T) -> JsValue {
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    value.serialize(&serializer).unwrap_or(JsValue::NULL)
}

#[wasm_bindgen]
pub struct GameEngine {
    state: GameState,
}

#[wasm_bindgen]
impl GameEngine {
    #[wasm_bindgen(constructor)]
    pub fn new(seed: u64) -> Self {
        Self {
            state: GameState::new(seed),
        }
    }

    pub fn reset(&mut self, seed: u64) -> JsValue {
        self.state = GameState::new(seed);
        to_js(&self.state.snapshot())
    }

    pub fn reset_scenario(&mut self, seed: u64, scenario: u8) -> JsValue {
        self.state = GameState::new_with_scenario(seed, scenario);
        to_js(&self.state.snapshot())
    }

    pub fn get_state(&self) -> JsValue {
        to_js(&self.state.snapshot())
    }

    pub fn get_state_for(&self, viewer: &str) -> JsValue {
        let faction = match viewer {
            "Axis" | "axis" => Faction::Axis,
            _ => Faction::Allies,
        };
        to_js(&self.state.snapshot_for(faction))
    }

    pub fn export_ai_state(&self) -> JsValue {
        to_js(&self.state.export_ai_state())
    }

    pub fn get_reachable_hexes(&self, unit_id: u32) -> JsValue {
        let reachable = self.state.get_reachable_hexes(unit_id);
        to_js(&reachable)
    }

    pub fn get_attackable_units(&self, unit_id: u32) -> JsValue {
        let targets = self.state.get_attackable_units(unit_id);
        to_js(&targets)
    }

    pub fn get_smoke_hexes(&self, unit_id: u32) -> JsValue {
        let hexes = self.state.get_smoke_hexes(unit_id);
        to_js(&hexes)
    }

    pub fn deploy_smoke(&mut self, unit_id: u32, target_q: i32, target_r: i32) -> JsValue {
        let events = self.state.deploy_smoke(unit_id, Hex::new(target_q, target_r));
        to_js(&events)
    }

    pub fn move_unit(&mut self, unit_id: u32, target_q: i32, target_r: i32) -> JsValue {
        let events = self.state.move_unit(unit_id, Hex::new(target_q, target_r));
        to_js(&events)
    }

    pub fn rotate_hull(&mut self, unit_id: u32, delta: i8) -> JsValue {
        let events = self.state.rotate_hull(unit_id, delta);
        to_js(&events)
    }

    pub fn set_overwatch(&mut self, unit_id: u32) -> JsValue {
        let events = self.state.set_overwatch(unit_id);
        to_js(&events)
    }

    pub fn fire_at(&mut self, attacker_id: u32, target_id: u32, ammo: &str) -> JsValue {
        let ammo_type = match ammo {
            "HE" | "he" => AmmoType::HE,
            _ => AmmoType::AP,
        };
        let events = self.state.fire_at(attacker_id, target_id, ammo_type);
        to_js(&events)
    }

    pub fn end_turn(&mut self) -> JsValue {
        let events = self.state.end_turn();
        to_js(&events)
    }
}

/// Devuelve la versión del motor compilado en WebAssembly (desde Cargo.toml).
#[wasm_bindgen]
pub fn engine_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Función ejecutada dentro del Web Worker (`ai-worker.js`) para planificar el turno de la IA
/// en Rust sin bloquear los 60 FPS del hilo principal del Canvas.
#[wasm_bindgen]
pub fn compute_ai_turn(state_val: JsValue, seed: u64, difficulty: u8) -> JsValue {
    let Ok(dto) = serde_wasm_bindgen::from_value::<AiStateDto>(state_val) else {
        return to_js(&Vec::<ai::AiCommand>::new());
    };
    let mut temp_state = GameState::from_ai_state(dto, seed);
    let commands = ai::plan_turn(&mut temp_state, difficulty);
    to_js(&commands)
}
