import init, { GameEngine } from '../pkg/panzer_engine.js';
import { SoundEffects } from './audio.js';
import { facingToAngle, hexKey, hexToPixel, pixelToHex } from './hex_math.js';
import { BattlefieldRenderer } from './renderer.js';

const canvas = document.getElementById('game-canvas');
const turnLabel = document.getElementById('turn-label');
const factionBadge = document.getElementById('faction-badge');
const unitDetails = document.getElementById('unit-details');
const combatLog = document.getElementById('combat-log');
const victoryBanner = document.getElementById('victory-banner');
const btnEndTurn = document.getElementById('btn-end-turn');
const btnReset = document.getElementById('btn-reset');
const btnAmmoAp = document.getElementById('btn-ammo-ap');
const btnAmmoHe = document.getElementById('btn-ammo-he');
const btnAmmoSmoke = document.getElementById('btn-ammo-smoke');
const toggleAi = document.getElementById('toggle-ai');
const aiStatus = document.getElementById('ai-status');
const scenarioSelect = document.getElementById('scenario-select');
const btnMute = document.getElementById('btn-mute');

const renderer = new BattlefieldRenderer(canvas);
const sfx = new SoundEffects();
const aiWorker = new Worker(new URL('./ai-worker.js', import.meta.url), { type: 'module' });

let engine = null;
let snapshot = null;
let seedCounter = 1944n;
let currentScenario = 0;
let aiBusy = false;
let aiRequestCounter = 0;
let activeAiRunId = 0;

let matchStats = createEmptyStats();

function createEmptyStats() {
  return {
    shots: 0,
    penetrations: 0,
    ricochets: 0,
    damage: 0,
    destroyed: 0,
  };
}

const uiState = {
  selectedUnitId: null,
  reachable: [],
  attackable: [],
  smokeHexes: [],
  hoverHex: null,
  validHexKeys: new Set(),
  visibleKeys: new Set(),
  ammo: 'AP',
  aiEnabled: true,
};

const animations = {
  moves: [],
  projectiles: [],
  bursts: [],
  floatingTexts: [],
  unitOverrides: new Map(),
};

function addLog(text, cssClass = '') {
  const li = document.createElement('li');
  li.textContent = text;
  if (cssClass) li.className = cssClass;
  combatLog.prepend(li);
  while (combatLog.children.length > 24) {
    combatLog.removeChild(combatLog.lastChild);
  }
}

function refreshSnapshot() {
  // En modo vs IA el jugador siempre observa el campo de batalla desde la visión de los Aliados
  snapshot = uiState.aiEnabled ? engine.get_state_for('Allies') : engine.get_state();
  uiState.validHexKeys = new Set(snapshot.tiles.map((t) => hexKey(t.q, t.r)));
  uiState.visibleKeys = new Set((snapshot.visible_hexes || []).map((h) => hexKey(h.q, h.r)));
  updateSelectionOverlays();
  updateHud();
}

function setAiBusy(busy, label = 'IA del Eje calculando táctica…') {
  aiBusy = busy;
  btnEndTurn.disabled = busy;
  aiStatus.textContent = label;
  aiStatus.style.display = busy ? 'block' : 'none';
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function requestAiPlan(aiState, seed) {
  return new Promise((resolve, reject) => {
    const requestId = ++aiRequestCounter;
    const onMessage = (event) => {
      const data = event.data || {};
      if (data.requestId !== requestId) return;
      aiWorker.removeEventListener('message', onMessage);
      if (data.type === 'AI_ERROR') {
        reject(new Error(data.error));
      } else {
        resolve(data.commands || []);
      }
    };
    aiWorker.addEventListener('message', onMessage);
    aiWorker.postMessage({ type: 'COMPUTE_TURN', requestId, state: aiState, seed: Number(seed) });
  });
}

async function runAxisAiTurn() {
  if (!uiState.aiEnabled || !engine || snapshot.winner || snapshot.active_faction !== 'Axis') {
    return;
  }
  const runId = ++activeAiRunId;
  setAiBusy(true, 'IA del Eje calculando táctica…');

  try {
    const exported = engine.export_ai_state();
    const commands = await requestAiPlan(exported, seedCounter + BigInt(snapshot.turn * 31));
    if (runId !== activeAiRunId) return;

    setAiBusy(true, 'IA del Eje ejecutando maniobras…');
    for (const cmd of commands) {
      if (runId !== activeAiRunId || snapshot.winner) return;
      let events = [];
      if (cmd.type === 'Move') {
        events = engine.move_unit(cmd.unit_id, cmd.q, cmd.r);
      } else if (cmd.type === 'Fire') {
        events = engine.fire_at(cmd.attacker_id, cmd.target_id, cmd.ammo || 'AP');
      } else if (cmd.type === 'Smoke') {
        events = engine.deploy_smoke(cmd.unit_id, cmd.q, cmd.r);
      }
      refreshSnapshot();
      if (events && events.length > 0) {
        enqueueEvents(events);
        await sleep(cmd.type === 'Fire' ? 620 : 420);
      }
    }

    if (runId !== activeAiRunId) return;
    if (!snapshot.winner && snapshot.active_faction === 'Axis') {
      const endEvents = engine.end_turn();
      refreshSnapshot();
      enqueueEvents(endEvents);
    }
  } catch (err) {
    console.error('Error en IA Web Worker:', err);
    addLog(`Error en IA: ${err.message}`, 'destroy');
  } finally {
    if (runId === activeAiRunId) {
      setAiBusy(false);
    }
  }
}

function setAmmo(ammo) {
  uiState.ammo = ammo;
  btnAmmoAp.className = `ammo-btn ${ammo === 'AP' ? 'active-ap' : ''}`;
  btnAmmoHe.className = `ammo-btn ${ammo === 'HE' ? 'active-he' : ''}`;
  btnAmmoSmoke.className = `ammo-btn ${ammo === 'SMOKE' ? 'active-smoke' : ''}`;
  if (snapshot) updateSelectionOverlays();
}

function updateSelectionOverlays() {
  if (uiState.selectedUnitId == null) {
    uiState.reachable = [];
    uiState.attackable = [];
    uiState.smokeHexes = [];
    return;
  }
  const unit = snapshot.units.find((u) => u.id === uiState.selectedUnitId && u.hp > 0);
  if (!unit || unit.faction !== snapshot.active_faction || snapshot.winner) {
    uiState.selectedUnitId = null;
    uiState.reachable = [];
    uiState.attackable = [];
    uiState.smokeHexes = [];
    return;
  }
  uiState.reachable = engine.get_reachable_hexes(unit.id) || [];
  uiState.attackable = engine.get_attackable_units(unit.id) || [];
  uiState.smokeHexes = engine.get_smoke_hexes(unit.id) || [];
}

function updateHud() {
  turnLabel.textContent = `Turno ${snapshot.turn}`;
  const isAllies = snapshot.active_faction === 'Allies';
  factionBadge.textContent = isAllies ? 'Aliados' : 'Eje';
  factionBadge.className = `faction-pill ${isAllies ? 'faction-allies' : 'faction-axis'}`;

  if (snapshot.winner) {
    const winnerEs = snapshot.winner === 'Allies' ? 'LOS ALIADOS' : 'EL EJE';
    victoryBanner.innerHTML = `
      <h2>VICTORIA PARA ${winnerEs}</h2>
      <div class="victory-stats">
        <div><span>Turnos</span><strong>${snapshot.turn}</strong></div>
        <div><span>Disparos</span><strong>${matchStats.shots}</strong></div>
        <div><span>Impactos / Rebotes</span><strong>${matchStats.penetrations} / ${matchStats.ricochets}</strong></div>
        <div><span>Daño total</span><strong>${matchStats.damage} HP</strong></div>
      </div>
      <button id="btn-play-again" style="width:100%;background:var(--accent);color:#161410;">Jugar de nuevo</button>
    `;
    victoryBanner.style.display = 'block';
    const btnAgain = document.getElementById('btn-play-again');
    if (btnAgain) btnAgain.onclick = () => restartMatch();
  } else {
    victoryBanner.style.display = 'none';
  }

  const unit = snapshot.units.find((u) => u.id === uiState.selectedUnitId);
  if (!unit) {
    unitDetails.className = 'muted-hint';
    unitDetails.textContent =
      'Haz clic en un tanque de la facción activa para mover (azul), girar chasis (Q/E, 1 AP) o disparar (rojo, 2 AP).';
    return;
  }

  const factionText = unit.faction === 'Allies' ? 'Aliados' : 'Eje';
  const canRotate = !aiBusy && !snapshot.winner && unit.faction === snapshot.active_faction && unit.ap >= 1;
  unitDetails.className = '';
  unitDetails.innerHTML = `
    <div class="unit-name">${unit.name}</div>
    <div class="unit-sub">${factionText} · Alcance ${unit.attack_range} hex · Pen ${unit.penetration} mm · Humo ${unit.smoke_charges}</div>
    <div class="stat-grid">
      <div class="stat-box">
        <div class="stat-label">Integridad (HP)</div>
        <div class="stat-val">${unit.hp} / ${unit.max_hp}</div>
      </div>
      <div class="stat-box">
        <div class="stat-label">Acción (AP)</div>
        <div class="stat-val">${unit.ap} / ${unit.max_ap}</div>
      </div>
    </div>
    <div class="card-title" style="margin-bottom:6px">Blindaje (mm)</div>
    <div class="armor-bar">
      <div class="armor-cell"><span>Frontal</span><strong>${unit.armor[0]}</strong></div>
      <div class="armor-cell"><span>Lateral</span><strong>${unit.armor[1]}</strong></div>
      <div class="armor-cell"><span>Trasero</span><strong>${unit.armor[2]}</strong></div>
    </div>
    <div class="rotate-row">
      <button id="btn-rot-left" class="rotate-btn" ${canRotate ? '' : 'disabled'}>↺ Girar [Q] (1 AP)</button>
      <button id="btn-rot-right" class="rotate-btn" ${canRotate ? '' : 'disabled'}>↻ Girar [E] (1 AP)</button>
    </div>
  `;

  const btnRotLeft = document.getElementById('btn-rot-left');
  const btnRotRight = document.getElementById('btn-rot-right');
  if (btnRotLeft) btnRotLeft.onclick = () => rotateSelected(1);
  if (btnRotRight) btnRotRight.onclick = () => rotateSelected(-1);
}

function enqueueEvents(events) {
  const now = performance.now();
  for (const ev of events) {
    if (ev.type === 'UnitMoved') {
      sfx.playMove();
      const points = ev.path.map((h) =>
        hexToPixel(h.q, h.r, renderer.hexSize, renderer.originX, renderer.originY)
      );
      animations.moves.push({
        unitId: ev.unit_id,
        points,
        start: now,
        stepMs: 140,
        finalAngle: facingToAngle(ev.hull_facing),
      });
    } else if (ev.type === 'HullRotated') {
      sfx.playRotate();
    } else if (ev.type === 'SmokeDeployed') {
      sfx.playSmoke();
      const pos = hexToPixel(ev.to.q, ev.to.r, renderer.hexSize, renderer.originX, renderer.originY);
      animations.floatingTexts.push({
        x: pos.x,
        y: pos.y - 14,
        text: 'HUMO (2t)',
        color: 'rgba(220, 236, 248, ALPHA)',
        start: now,
        duration: 950,
      });
      addLog(`${ev.unit_name} lanza cortina de humo (2 turnos).`, 'turn');
    } else if (ev.type === 'ShotFired') {
      matchStats.shots += 1;
      if (ev.penetrated) {
        matchStats.penetrations += 1;
        matchStats.damage += ev.damage;
      } else {
        matchStats.ricochets += 1;
      }
      sfx.playCannon(ev.ammo);
      const from = hexToPixel(ev.from.q, ev.from.r, renderer.hexSize, renderer.originX, renderer.originY);
      const to = hexToPixel(ev.to.q, ev.to.r, renderer.hexSize, renderer.originX, renderer.originY);
      const travelMs = 240;

      setTimeout(() => {
        if (ev.penetrated) {
          sfx.playExplosion(ev.ammo === 'HE');
        } else {
          sfx.playRicochet();
        }
      }, travelMs);

      animations.projectiles.push({
        fromX: from.x,
        fromY: from.y,
        toX: to.x,
        toY: to.y,
        start: now,
        duration: travelMs,
      });

      animations.bursts.push({
        x: to.x,
        y: to.y,
        start: now + travelMs,
        duration: ev.ammo === 'HE' ? 480 : 380,
        penetrated: ev.penetrated,
        big: ev.ammo === 'HE',
      });

      animations.floatingTexts.push({
        x: to.x,
        y: to.y - 16,
        text: ev.penetrated
          ? `-${ev.damage}`
          : ev.ricochet_by_angle
            ? 'REBOTE ∠'
            : 'REBOTE',
        color: ev.penetrated ? 'rgba(255, 105, 97, ALPHA)' : 'rgba(245, 208, 97, ALPHA)',
        start: now + travelMs,
        duration: 1000,
      });

      addLog(ev.message, ev.penetrated ? 'hit' : 'ricochet');
    } else if (ev.type === 'UnitDestroyed') {
      matchStats.destroyed += 1;
      setTimeout(() => sfx.playExplosion(true), 240);
      const pos = hexToPixel(ev.pos.q, ev.pos.r, renderer.hexSize, renderer.originX, renderer.originY);
      animations.bursts.push({
        x: pos.x,
        y: pos.y,
        start: now + 240,
        duration: 650,
        penetrated: true,
        big: true,
      });
      addLog(`¡${ev.name} destruido!`, 'destroy');
    } else if (ev.type === 'TurnChanged') {
      const fac = ev.active_faction === 'Allies' ? 'Aliados' : 'Eje';
      addLog(`Turno ${ev.turn} — Juegan ${fac}`, 'turn');
    } else if (ev.type === 'GameOver') {
      const fac = ev.winner === 'Allies' ? 'Aliados' : 'Eje';
      addLog(`Fin de la batalla: victoria para ${fac}`, 'destroy');
    }
  }
}

function updateAnimations(now) {
  animations.unitOverrides.clear();

  animations.moves = animations.moves.filter((m) => {
    const segs = m.points.length - 1;
    if (segs <= 0) return false;
    const totalMs = segs * m.stepMs;
    const elapsed = now - m.start;
    if (elapsed >= totalMs) return false;

    const segFloat = elapsed / m.stepMs;
    const segIdx = Math.min(segs - 1, Math.floor(segFloat));
    const localT = segFloat - segIdx;
    const p0 = m.points[segIdx];
    const p1 = m.points[segIdx + 1];
    const angle = Math.atan2(p1.y - p0.y, p1.x - p0.x);

    animations.unitOverrides.set(m.unitId, {
      x: p0.x + (p1.x - p0.x) * localT,
      y: p0.y + (p1.y - p0.y) * localT,
      hullAngle: angle,
      turretAngle: angle,
    });
    return true;
  });

  animations.projectiles = animations.projectiles.filter((p) => now < p.start + p.duration);
  animations.bursts = animations.bursts.filter((b) => now < b.start + b.duration);
  animations.floatingTexts = animations.floatingTexts.filter((f) => now < f.start + f.duration);
}

function handleCanvasClick(event) {
  if (!snapshot || snapshot.winner || aiBusy) return;
  if (uiState.aiEnabled && snapshot.active_faction === 'Axis') return;
  const rect = canvas.getBoundingClientRect();
  const px = event.clientX - rect.left;
  const py = event.clientY - rect.top;
  const clicked = pixelToHex(px, py, renderer.hexSize, renderer.originX, renderer.originY);

  // 0. En modo Humo: desplegar granada de humo en hexágono válido
  if (uiState.selectedUnitId != null && uiState.ammo === 'SMOKE') {
    const smokeDest = uiState.smokeHexes.find((h) => h.q === clicked.q && h.r === clicked.r);
    if (smokeDest) {
      const events = engine.deploy_smoke(uiState.selectedUnitId, smokeDest.q, smokeDest.r);
      setAmmo('AP');
      refreshSnapshot();
      enqueueEvents(events);
      return;
    }
  }

  // 1. ¿Se hizo clic en un enemigo atacable?
  if (uiState.selectedUnitId != null) {
    const target = uiState.attackable.find((t) => t.q === clicked.q && t.r === clicked.r);
    if (target) {
      const events = engine.fire_at(uiState.selectedUnitId, target.unit_id, uiState.ammo);
      refreshSnapshot();
      enqueueEvents(events);
      return;
    }

    // 2. ¿Se hizo clic en un hexágono azul alcanzable?
    const dest = uiState.reachable.find((h) => h.q === clicked.q && h.r === clicked.r);
    if (dest) {
      const events = engine.move_unit(uiState.selectedUnitId, dest.q, dest.r);
      refreshSnapshot();
      enqueueEvents(events);
      return;
    }
  }

  // 3. ¿Se hizo clic en un tanque aliado (de la facción activa)?
  const clickedUnit = snapshot.units.find(
    (u) => u.hp > 0 && u.pos.q === clicked.q && u.pos.r === clicked.r
  );
  if (clickedUnit && clickedUnit.faction === snapshot.active_faction) {
    uiState.selectedUnitId = clickedUnit.id;
    updateSelectionOverlays();
    updateHud();
    return;
  }

  // 4. Clic fuera: deseleccionar
  uiState.selectedUnitId = null;
  updateSelectionOverlays();
  updateHud();
}

function rotateSelected(delta) {
  if (!engine || !snapshot || snapshot.winner || aiBusy || uiState.selectedUnitId == null) return;
  const events = engine.rotate_hull(uiState.selectedUnitId, delta);
  if (events && events.length > 0) {
    refreshSnapshot();
    enqueueEvents(events);
  }
}

function restartMatch() {
  activeAiRunId += 1;
  setAiBusy(false);
  seedCounter += 1n;
  matchStats = createEmptyStats();
  engine.reset_scenario(seedCounter, currentScenario);
  uiState.selectedUnitId = null;
  combatLog.innerHTML = '';
  renderer.invalidateTerrainCache();
  refreshSnapshot();
  const label = scenarioSelect.options[scenarioSelect.selectedIndex]?.text || 'Batalla';
  addLog(`${label} — Turno 1 (Aliados).`, 'turn');
}

function handleCanvasMove(event) {
  if (!snapshot) return;
  const rect = canvas.getBoundingClientRect();
  const px = event.clientX - rect.left;
  const py = event.clientY - rect.top;
  uiState.hoverHex = pixelToHex(px, py, renderer.hexSize, renderer.originX, renderer.originY);
}

function frame(now) {
  updateAnimations(now);
  renderer.render(snapshot, uiState, animations, now);
  requestAnimationFrame(frame);
}

async function start() {
  await init();
  engine = new GameEngine(seedCounter);
  refreshSnapshot();
  renderer.resize(snapshot.width, snapshot.height);
  addLog('Batalla iniciada — Turno 1 (Aliados).', 'turn');

  canvas.addEventListener('click', handleCanvasClick);
  canvas.addEventListener('mousemove', handleCanvasMove);
  window.addEventListener('resize', () => {
    if (snapshot) renderer.resize(snapshot.width, snapshot.height);
  });

  btnEndTurn.addEventListener('click', () => {
    if (!engine || snapshot.winner || aiBusy) return;
    const events = engine.end_turn();
    uiState.selectedUnitId = null;
    refreshSnapshot();
    enqueueEvents(events);
    if (uiState.aiEnabled && snapshot.active_faction === 'Axis' && !snapshot.winner) {
      runAxisAiTurn();
    }
  });

  btnReset.addEventListener('click', () => restartMatch());

  scenarioSelect.addEventListener('change', () => {
    currentScenario = Number(scenarioSelect.value) || 0;
    restartMatch();
  });

  btnMute.addEventListener('click', () => {
    sfx.setMuted(!sfx.muted);
    btnMute.textContent = sfx.muted ? '🔇' : '🔊';
  });

  toggleAi.addEventListener('change', () => {
    uiState.aiEnabled = toggleAi.checked;
    refreshSnapshot();
    if (uiState.aiEnabled && snapshot.active_faction === 'Axis' && !snapshot.winner && !aiBusy) {
      runAxisAiTurn();
    }
  });

  btnAmmoAp.addEventListener('click', () => setAmmo('AP'));
  btnAmmoHe.addEventListener('click', () => setAmmo('HE'));
  btnAmmoSmoke.addEventListener('click', () => setAmmo('SMOKE'));
  window.addEventListener('keydown', (e) => {
    if (e.key === '1') setAmmo('AP');
    if (e.key === '2') setAmmo('HE');
    if (e.key === '3') setAmmo('SMOKE');
    if (e.key === 'q' || e.key === 'Q') rotateSelected(1);
    if (e.key === 'e' || e.key === 'E') rotateSelected(-1);
  });

  requestAnimationFrame(frame);
}

start().catch((err) => {
  console.error('Error iniciando Panzer Wasm:', err);
  addLog(`Error cargando Wasm: ${err.message}`, 'destroy');
});
