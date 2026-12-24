mod combat;
mod hex;
mod state;

use combat::AmmoType;
use hex::Hex;
use serde::Serialize;
use state::GameState;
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

    pub fn get_state(&self) -> JsValue {
        to_js(&self.state.snapshot())
    }

    pub fn get_reachable_hexes(&self, unit_id: u32) -> JsValue {
        let reachable = self.state.get_reachable_hexes(unit_id);
        to_js(&reachable)
    }

    pub fn get_attackable_units(&self, unit_id: u32) -> JsValue {
        let targets = self.state.get_attackable_units(unit_id);
        to_js(&targets)
    }

    pub fn move_unit(&mut self, unit_id: u32, target_q: i32, target_r: i32) -> JsValue {
        let events = self.state.move_unit(unit_id, Hex::new(target_q, target_r));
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
