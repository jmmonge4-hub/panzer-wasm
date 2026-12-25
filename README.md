# Panzer Wasm (`v0.4.0`)

Juego de estrategia táctica por turnos de tanques de la Segunda Guerra Mundial en mapa hexagonal, escrito con motor lógico e IA en **Rust compilado a WebAssembly (Wasm)** y frontend en **HTML5 Canvas + JavaScript ES Modules** sin frameworks.

Combina el blindaje direccional y la orientación de chasis de *Steel Panthers*, los Puntos de Acción, humo y emboscadas de *Battle Academy*, y la lectura clara en tablero hexagonal de *Panzer General*.

---

## Despliegues en Producción

Cada `git push` a `main` actualiza automáticamente los tres alojamientos estáticos (sirviendo `web/` con `web/pkg/` ya compilado):

- **Vercel:** https://panzer-wasm.vercel.app
- **Render:** https://panzer-wasm.onrender.com
- **GitHub Pages:** https://jmmonge4-hub.github.io/panzer-wasm/

La esquina superior derecha del panel HUD muestra la versión leída directamente desde el binario Wasm (`v0.4.0 · Wasm`).

---

## Arquitectura y Stack Tecnológico

- **Motor de reglas e IA (`engine/`):** Rust (`panzer_engine` `cdylib` + `rlib`) compilado con `wasm-pack` y `wasm-bindgen`, serializado con `serde` y `serde-wasm-bindgen` (`Serializer::json_compatible()`).
- **Patrón Comando → Evento:** Rust es la única fuente de verdad (*Single Source of Truth*). El frontend envía comandos (`move_unit`, `fire_at`, `rotate_hull`, `deploy_smoke`, `set_overwatch`, `end_turn`) y recibe eventos (`UnitMoved`, `HullRotated`, `SmokeDeployed`, `OverwatchSet`, `OverwatchTriggered`, `ShotFired`, `UnitDestroyed`, `TurnChanged`, `GameOver`) que el Canvas anima a 60 FPS.
- **Determinismo:** `rand_chacha` (`ChaCha8Rng`) inicializado con semilla `u64`, permitiendo combates reproducibles y **repetición completa de la batalla (*Replay*)**.
- **IA sin bloqueo de FPS:** la IA táctica del Eje corre en Rust/Wasm dentro de un **Web Worker** dedicado (`web/src/ai-worker.js`).
- **Rendimiento y audio cero dependencias:**
  - Caché del terreno estático en `OffscreenCanvas` (una sola copia `drawImage` por frame).
  - Efectos de sonido procedurales (cañón AP/HE, explosión, rebote metálico, lanzador/siseo de humo, motor y giro) sintetizados con **Web Audio API** (`web/src/audio.js`).
- **Rutas 100 % relativas:** todo el frontend usa rutas relativas (`./src/main.js`, `../pkg/panzer_engine.js`, `./ai-worker.js`) para compatibilidad total con subrutas de GitHub Pages.

---

## Estructura del Repositorio

```text
panzer-wasm/
├── .gitignore                  # Ignora engine/target/, mantiene web/pkg/
├── .github/
│   └── workflows/
│       └── pages.yml           # Despliegue automático de web/ en GitHub Pages
├── README.md                   # Esta documentación
├── engine/                     # Crate Rust (panzer_engine v0.4.0)
│   ├── Cargo.toml
│   ├── Cargo.lock
│   └── src/
│       ├── lib.rs              # Fachada #[wasm_bindgen] (GameEngine, compute_ai_turn, engine_version)
│       ├── hex.rs              # Coordenadas axiales (q, r), vecinos, distancia, dirección y LoS
│       ├── state.rs            # Tablero 12x10, 3 escenarios, unidades, humo, Overwatch y Dijkstra
│       ├── combat.rs           # Blindaje direccional (F/L/T), munición AP/HE y ángulos de rebote
│       └── ai.rs               # IA táctica en Rust (Recluta / Veterano / Mariscal)
└── web/                        # Carpeta pública servida en Vercel, Render y GitHub Pages
    ├── index.html              # Canvas responsivo (desktop + móvil/tablet) y HUD táctico
    ├── pkg/                    # Salida compilada y optimizada con wasm-opt (versionada en Git)
    └── src/
        ├── main.js             # Carga Wasm, bucle 60 FPS, input, Web Worker y Replay
        ├── renderer.js         # Renderizado por capas, OffscreenCanvas, Fog of War y vista previa de tiro
        ├── hex_math.js         # Conversión Píxel <-> Hexágono axial pointy-top
        ├── ai-worker.js        # Web Worker que ejecuta compute_ai_turn en segundo plano
        └── audio.js            # Sintetizador de efectos de sonido con Web Audio API
```

---

## Funcionalidades Implementadas

### 1. MVP Base (`v0.1.0`)
- Tablero hexagonal `12x10` con búsqueda de rutas por coste de terreno (Dijkstra) y Puntos de Acción (AP).
- Chasis y torreta vectoriales independientes con barras de vida y pips de AP.
- Combate con blindaje direccional (**Frontal / Lateral / Trasero**), caída de penetración por distancia y cobertura por terreno.
- Registro táctico en pantalla con el resultado de cada disparo.

### 2. Táctica Avanzada (`v0.2.0`)
- **Línea de Visión (*raycasting* hexagonal):** los bosques intermedios bloquean la visión y los disparos; las colinas bloquean salvo que origen o destino estén en altura (`+1` visión en colina).
- **Niebla de Guerra (*Fog of War*):** las casillas fuera de visión se oscurecen y los tanques enemigos ocultos no se envían al cliente hasta ser detectados.
- **Munición `AP` vs `HE` y ángulos de rebote:**
  - **AP (Perforante):** alta penetración contra blindaje, pero con `22%` de riesgo de rebote en ángulos oblicuos (salvo sobrepenetración `≥ 1.4x`).
  - **HE (Alto Explosivo):** nunca rebota; siempre causa daño garantizado (útil contra blindajes pesados frontales o para rematar).
- **Caché de terreno en `OffscreenCanvas`.**

### 3. IA Enemiga en Web Worker (`v0.3.0`)
- Planificador táctico en Rust (`engine/src/ai.rs`) ejecutado en `web/src/ai-worker.js`.
- Alternancia **vs IA automática** o **2 jugadores (hotseat)** desde el HUD.
- En modo vs IA el jugador mantiene su propia Niebla de Guerra mientras el Eje ejecuta sus maniobras animadas paso a paso.

### 4. Expansión Táctica y Pulido (`v0.4.0`)
- **Emboscada (*Overwatch*, `2 AP`):** pone un tanque en guardia (`OW`); dispara automáticamente si un enemigo entra en su alcance y LoS durante el turno rival, deteniendo su avance.
- **Vista previa de tiro al pasar el ratón:** línea punteada de mira + tarjeta flotante con zona de impacto, blindaje efectivo, penetración estimada, **% de penetración** y aviso de ángulo oblicuo.
- **Granadas de humo táctico (`2 AP`, alcance `3`, 2 turnos completos):** bloquean la Línea de Visión (excepto a quemarropa a distancia `1`); la IA también las usa defensivamente cuando está dañada y expuesta.
- **Girar chasis sin moverse (`1 AP`):** rotación paso a paso (`Q` / `E`) para encarar el blindaje frontal.
- **4 unidades por bando** (incluyendo exploradores rápidos y cazacarros sin torreta *StuG III*).
- **3 escenarios seleccionables:** *Bocage de Normandía*, *Paso de Kursk* y *Cruce del Río*.
- **3 niveles de dificultad de la IA:** *Recluta*, *Veterano* y *Mariscal* (flanqueos agresivos, humo defensivo y emboscadas *Overwatch*).
- **Sonidos procedurales** con botón de silencio (`🔊` / `🔇`), **estadísticas de fin de batalla**, **diseño adaptable a móvil/tablet** y **Replay determinista (`▶`)**.

---

## Unidades y Terrenos

### Unidades (`v0.4.0`)

| Bando | Unidad | Clase | Torreta | HP | AP | Blindaje F/L/T (mm) | Pen (mm) | Alcance | Visión | Humo |
|---|---|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| Aliados | **M4 Sherman** | Medio | Sí | 100 | 4 | 76 / 38 / 38 | 108 | 4 | 5 | 2 |
| Aliados | **M4A3E8 Easy Eight** | Medio | Sí | 105 | 4 | 82 / 45 / 38 | 125 | 5 | 5 | 2 |
| Aliados | **M3 Stuart** | Explorador | Sí | 65 | 6 | 42 / 25 / 20 | 78 | 4 | 7 | 3 |
| Aliados | **M36 Jackson** | Cazacarros | Sí | 85 | 4 | 55 / 28 / 22 | 142 | 6 | 5 | 2 |
| Eje | **Panzer IV Ausf. H** | Medio | Sí | 95 | 4 | 80 / 35 / 25 | 115 | 4 | 5 | 2 |
| Eje | **Tiger I Ausf. E** | Pesado | Sí | 140 | 3 | 110 / 80 / 60 | 145 | 5 | 5 | 2 |
| Eje | **Sd.Kfz. 222** | Explorador | Sí | 60 | 6 | 32 / 18 / 15 | 72 | 4 | 7 | 3 |
| Eje | **StuG III Ausf. G** | Cazacarros | No | 95 | 4 | 95 / 35 / 25 | 132 | 5 | 5 | 2 |

### Terrenos

| Terreno | Coste AP | Cobertura | Efecto en Línea de Visión |
|---|:---:|:---:|---|
| **Llanura** | 1 | +0 mm | Abierta |
| **Bosque** | 2 | +15 mm | Bloquea visión a través de él |
| **Colina** | 2 | +10 mm | Bloquea si ni origen ni destino están en colina; otorga `+1` visión |
| **Agua** | Intransitable | — | Abierta |
| **Humo táctico** | *(capa temporal)* | — | Bloquea visión durante 2 turnos completos (salvo distancia `1`) |

---

## Controles y Atajos

- **Clic en tanque aliado:** seleccionar unidad.
- **Clic en hexágono azul:** mover unidad.
- **Pasar ratón / clic en enemigo rojo:** ver vista previa de penetración / disparar (`2 AP`).
- **`1` / `2` / `3`:** seleccionar **AP Perforante**, **HE Explosiva** o **Granada de Humo**.
- **`Q` / `E`:** girar chasis a izquierda o derecha sin moverse (`1 AP`).
- **`O`:** activar **Emboscada (*Overwatch*)** (`2 AP`).
- **`▶`:** reproducir la repetición determinista de la batalla actual.

---

## Desarrollo Local y Compilación

Requisitos: `rustup` con target `wasm32-unknown-unknown`, `wasm-pack` y `python3`.

```bash
# 1. Ejecutar los 9 tests unitarios del motor en Rust
cargo test --manifest-path engine/Cargo.toml

# 2. Compilar el motor a WebAssembly y actualizar web/pkg/
cd engine
wasm-pack build --target web --out-dir ../web/pkg
rm -f ../web/pkg/.gitignore

# 3. Levantar servidor local para probar
cd ..
python3 -m http.server 8080 --directory web
```

Abrir http://localhost:8080 en el navegador.

---

## Historial de Commits Principales

- `d92ccd5` — MVP inicial + Fase 2 (Línea de Visión, Niebla de Guerra, AP/HE, `OffscreenCanvas`).
- `0f20fa0` — Fase 3: IA táctica del Eje en Rust ejecutada en Web Worker (`ai-worker.js`).
- `3693e94` — Giro de chasis (`Q`/`E`), 3 escenarios tácticos, sonidos Web Audio API y estadísticas de batalla.
- `41fe5bc` — Granadas de humo táctico (bloqueo LoS 2 turnos + humo defensivo de la IA).
- `9a9609d` — Emboscadas (*Overwatch*), vista previa de tiro, exploradores y *StuG III*, dificultad de IA, diseño móvil y *Replay* determinista.
- `b8030b9` — Corrección de sincronización en interpolación de animaciones (`rAF` vs `performance.now()`).
- `633c358` — Insignia de versión `v0.4.0 · Wasm` leída directamente desde el binario WebAssembly.
