/* tslint:disable */
/* eslint-disable */

export class GameEngine {
    free(): void;
    [Symbol.dispose](): void;
    deploy_smoke(unit_id: number, target_q: number, target_r: number): any;
    end_turn(): any;
    export_ai_state(): any;
    fire_at(attacker_id: number, target_id: number, ammo: string): any;
    get_attackable_units(unit_id: number): any;
    get_reachable_hexes(unit_id: number): any;
    get_smoke_hexes(unit_id: number): any;
    get_state(): any;
    get_state_for(viewer: string): any;
    move_unit(unit_id: number, target_q: number, target_r: number): any;
    constructor(seed: bigint);
    reset(seed: bigint): any;
    reset_scenario(seed: bigint, scenario: number): any;
    rotate_hull(unit_id: number, delta: number): any;
    set_overwatch(unit_id: number): any;
}

/**
 * Función ejecutada dentro del Web Worker (`ai-worker.js`) para planificar el turno de la IA
 * en Rust sin bloquear los 60 FPS del hilo principal del Canvas.
 */
export function compute_ai_turn(state_val: any, seed: bigint, difficulty: number): any;

/**
 * Devuelve la versión del motor compilado en WebAssembly (desde Cargo.toml).
 */
export function engine_version(): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_gameengine_free: (a: number, b: number) => void;
    readonly compute_ai_turn: (a: any, b: bigint, c: number) => any;
    readonly engine_version: () => [number, number];
    readonly gameengine_deploy_smoke: (a: number, b: number, c: number, d: number) => any;
    readonly gameengine_end_turn: (a: number) => any;
    readonly gameengine_export_ai_state: (a: number) => any;
    readonly gameengine_fire_at: (a: number, b: number, c: number, d: number, e: number) => any;
    readonly gameengine_get_attackable_units: (a: number, b: number) => any;
    readonly gameengine_get_reachable_hexes: (a: number, b: number) => any;
    readonly gameengine_get_smoke_hexes: (a: number, b: number) => any;
    readonly gameengine_get_state: (a: number) => any;
    readonly gameengine_get_state_for: (a: number, b: number, c: number) => any;
    readonly gameengine_move_unit: (a: number, b: number, c: number, d: number) => any;
    readonly gameengine_new: (a: bigint) => number;
    readonly gameengine_reset: (a: number, b: bigint) => any;
    readonly gameengine_reset_scenario: (a: number, b: bigint, c: number) => any;
    readonly gameengine_rotate_hull: (a: number, b: number, c: number) => any;
    readonly gameengine_set_overwatch: (a: number, b: number) => any;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
