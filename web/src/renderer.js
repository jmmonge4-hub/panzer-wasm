import { SQRT3, facingToAngle, hexCorners, hexKey, hexToPixel } from './hex_math.js';

const TERRAIN_COLORS = {
  Plains: { fill: '#5b6b49', stroke: '#485639' },
  Forest: { fill: '#355739', stroke: '#27432a' },
  Hill: { fill: '#826d4b', stroke: '#665438' },
  Water: { fill: '#2a5577', stroke: '#1f415c' },
};

const HIT_ZONE_SHORT = {
  Front: 'F',
  Side: 'L',
  Rear: 'T',
};

export class BattlefieldRenderer {
  constructor(canvas) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.hexSize = 36;
    this.originX = 60;
    this.originY = 60;
    this.width = 0;
    this.height = 0;
    this.dpr = 1;
    this.terrainCache = null;
  }

  resize(mapWidth, mapHeight) {
    const rect = this.canvas.parentElement.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    this.dpr = dpr;
    this.width = rect.width;
    this.height = rect.height;
    this.canvas.width = Math.floor(rect.width * dpr);
    this.canvas.height = Math.floor(rect.height * dpr);
    this.ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    // Calcular hexSize óptimo para encajar el tablero 12x10 con márgenes
    const padX = 48;
    const padY = 48;
    const maxHexW = (this.width - padX * 2) / ((mapWidth + 0.5) * SQRT3);
    const maxHexH = (this.height - padY * 2) / (1.5 * (mapHeight - 1) + 2);
    this.hexSize = Math.max(18, Math.min(46, Math.min(maxHexW, maxHexH)));

    const gridPixelW = (mapWidth - 0.5) * SQRT3 * this.hexSize;
    const gridPixelH = 1.5 * (mapHeight - 1) * this.hexSize;
    this.originX = (this.width - gridPixelW) / 2;
    this.originY = (this.height - gridPixelH) / 2;
    this.terrainCache = null;
  }

  invalidateTerrainCache() {
    this.terrainCache = null;
  }

  buildTerrainCache(snapshot) {
    const w = this.canvas.width;
    const h = this.canvas.height;
    if (w <= 0 || h <= 0) return;

    const cache =
      typeof OffscreenCanvas !== 'undefined'
        ? new OffscreenCanvas(w, h)
        : Object.assign(document.createElement('canvas'), { width: w, height: h });
    const cctx = cache.getContext('2d');
    cctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);

    for (const tile of snapshot.tiles) {
      const { x, y } = hexToPixel(tile.q, tile.r, this.hexSize, this.originX, this.originY);
      this.drawTerrainHex(cctx, x, y, tile.terrain);
    }
    this.terrainCache = cache;
  }

  render(snapshot, uiState, animations, now) {
    const ctx = this.ctx;
    ctx.clearRect(0, 0, this.width, this.height);
    if (!snapshot) return;

    // 1. Capa de terreno estático cacheada en OffscreenCanvas
    if (!this.terrainCache) {
      this.buildTerrainCache(snapshot);
    }
    if (this.terrainCache) {
      ctx.drawImage(this.terrainCache, 0, 0, this.width, this.height);
    }

    // 1b. Niebla de Guerra (oscurece hexágonos fuera de la línea de visión activa)
    this.drawFogOfWar(snapshot, uiState);

    // 2. Capa de overlays tácticos (alcance de movimiento azul y objetivos rojos)
    this.drawTacticalOverlays(uiState, now);

    // 3. Capa de unidades (tanques vectoriales)
    for (const unit of snapshot.units) {
      if (unit.hp <= 0) {
        const { x, y } = hexToPixel(unit.pos.q, unit.pos.r, this.hexSize, this.originX, this.originY);
        this.drawWreck(x, y, unit.hull_facing);
        continue;
      }

      const override = animations.unitOverrides.get(unit.id);
      const pos = override
        ? { x: override.x, y: override.y }
        : hexToPixel(unit.pos.q, unit.pos.r, this.hexSize, this.originX, this.originY);
      const hullFacing = override?.hullAngle ?? facingToAngle(unit.hull_facing);
      const turretFacing = override?.turretAngle ?? facingToAngle(unit.turret_facing);
      const isSelected = uiState.selectedUnitId === unit.id;
      const isActive = unit.faction === snapshot.active_faction && !snapshot.winner;

      this.drawTank(pos.x, pos.y, unit, hullFacing, turretFacing, isSelected, isActive);
    }

    // 3b. Capa de nubes de humo táctico (bloquean Línea de Visión)
    this.drawSmokeClouds(snapshot, now);

    // 3c. Vista previa de tiro (línea de mira + tooltip de penetración al pasar el ratón)
    this.drawHoverAimPreview(snapshot, uiState);

    // 4. Capa de proyectiles, explosiones y texto flotante
    this.drawEffects(animations, now);
  }

  drawHexPath(ctx, cx, cy, size) {
    const corners = hexCorners(cx, cy, size);
    ctx.beginPath();
    ctx.moveTo(corners[0].x, corners[0].y);
    for (let i = 1; i < 6; i++) {
      ctx.lineTo(corners[i].x, corners[i].y);
    }
    ctx.closePath();
  }

  drawTerrainHex(ctx, cx, cy, terrain) {
    const style = TERRAIN_COLORS[terrain] || TERRAIN_COLORS.Plains;

    this.drawHexPath(ctx, cx, cy, this.hexSize - 0.6);
    ctx.fillStyle = style.fill;
    ctx.fill();
    ctx.strokeStyle = style.stroke;
    ctx.lineWidth = 1.2;
    ctx.stroke();

    const s = this.hexSize;
    if (terrain === 'Forest') {
      const trees = [
        { dx: -s * 0.25, dy: -s * 0.14, r: s * 0.22 },
        { dx: s * 0.22, dy: -s * 0.1, r: s * 0.2 },
        { dx: 0, dy: s * 0.2, r: s * 0.24 },
      ];
      for (const t of trees) {
        ctx.beginPath();
        ctx.arc(cx + t.dx, cy + t.dy, t.r, 0, Math.PI * 2);
        ctx.fillStyle = '#203c24';
        ctx.fill();
        ctx.beginPath();
        ctx.arc(cx + t.dx - t.r * 0.2, cy + t.dy - t.r * 0.2, t.r * 0.65, 0, Math.PI * 2);
        ctx.fillStyle = '#3d6e43';
        ctx.fill();
      }
    } else if (terrain === 'Hill') {
      ctx.strokeStyle = 'rgba(235, 214, 175, 0.32)';
      ctx.lineWidth = 1.4;
      for (const scale of [0.62, 0.36]) {
        ctx.beginPath();
        ctx.ellipse(cx, cy, s * scale * 0.85, s * scale * 0.52, -0.25, 0, Math.PI * 2);
        ctx.stroke();
      }
    } else if (terrain === 'Water') {
      ctx.strokeStyle = 'rgba(154, 210, 245, 0.35)';
      ctx.lineWidth = 1.3;
      for (const row of [-0.22, 0.08, 0.34]) {
        ctx.beginPath();
        ctx.moveTo(cx - s * 0.36, cy + s * row);
        ctx.quadraticCurveTo(cx, cy + s * (row - 0.1), cx + s * 0.36, cy + s * row);
        ctx.stroke();
      }
    }
  }

  drawFogOfWar(snapshot, uiState) {
    const ctx = this.ctx;
    ctx.fillStyle = 'rgba(8, 12, 16, 0.56)';
    for (const tile of snapshot.tiles) {
      if (uiState.visibleKeys.has(hexKey(tile.q, tile.r))) continue;
      const { x, y } = hexToPixel(tile.q, tile.r, this.hexSize, this.originX, this.originY);
      this.drawHexPath(ctx, x, y, this.hexSize - 0.4);
      ctx.fill();
    }
  }

  drawTacticalOverlays(uiState, now) {
    const ctx = this.ctx;
    const pulse = 0.55 + 0.25 * Math.sin(now * 0.006);

    // En modo Humo: resaltar hexágonos alcanzables para granada de humo
    if (uiState.ammo === 'SMOKE' && uiState.smokeHexes.length > 0) {
      for (const hex of uiState.smokeHexes) {
        const { x, y } = hexToPixel(hex.q, hex.r, this.hexSize, this.originX, this.originY);
        this.drawHexPath(ctx, x, y, this.hexSize - 2);
        ctx.fillStyle = `rgba(195, 215, 228, ${0.18 + pulse * 0.1})`;
        ctx.fill();
        ctx.strokeStyle = 'rgba(215, 232, 245, 0.85)';
        ctx.lineWidth = 1.8;
        ctx.stroke();
      }
    } else {
      // Hexágonos alcanzables en azul
      for (const hex of uiState.reachable) {
        const { x, y } = hexToPixel(hex.q, hex.r, this.hexSize, this.originX, this.originY);
        this.drawHexPath(ctx, x, y, this.hexSize - 2);
        ctx.fillStyle = 'rgba(70, 155, 240, 0.30)';
        ctx.fill();
        ctx.strokeStyle = 'rgba(118, 192, 255, 0.85)';
        ctx.lineWidth = 1.8;
        ctx.stroke();

        ctx.fillStyle = 'rgba(230, 244, 255, 0.82)';
        ctx.font = `600 ${Math.max(10, Math.round(this.hexSize * 0.28))}px sans-serif`;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText(`${hex.cost}`, x, y);
      }

      // Enemigos en rango de disparo en rojo
      for (const target of uiState.attackable) {
        const { x, y } = hexToPixel(target.q, target.r, this.hexSize, this.originX, this.originY);
        this.drawHexPath(ctx, x, y, this.hexSize - 2);
        ctx.fillStyle = `rgba(225, 65, 65, ${0.22 + pulse * 0.16})`;
        ctx.fill();
        ctx.strokeStyle = `rgba(255, 110, 110, ${0.65 + pulse * 0.35})`;
        ctx.lineWidth = 2.4;
        ctx.stroke();

        // Etiqueta de zona de impacto (F / L / T) + aviso de ángulo oblicuo con AP
        const badge = HIT_ZONE_SHORT[target.hit_zone] || '?';
        const label = target.oblique && uiState.ammo === 'AP' ? `${badge}!` : badge;
        ctx.fillStyle = 'rgba(20, 14, 14, 0.88)';
        ctx.beginPath();
        ctx.arc(x + this.hexSize * 0.48, y - this.hexSize * 0.42, this.hexSize * 0.26, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = target.oblique && uiState.ammo === 'AP' ? '#ffd166' : '#ff9a9a';
        ctx.font = `700 ${Math.max(9, Math.round(this.hexSize * 0.25))}px sans-serif`;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText(label, x + this.hexSize * 0.48, y - this.hexSize * 0.42);
      }
    }

    // Hover sutil
    if (uiState.hoverHex) {
      const key = hexKey(uiState.hoverHex.q, uiState.hoverHex.r);
      if (uiState.validHexKeys.has(key)) {
        const { x, y } = hexToPixel(
          uiState.hoverHex.q,
          uiState.hoverHex.r,
          this.hexSize,
          this.originX,
          this.originY
        );
        this.drawHexPath(ctx, x, y, this.hexSize - 1.5);
        ctx.strokeStyle = 'rgba(255, 255, 255, 0.42)';
        ctx.lineWidth = 1.6;
        ctx.stroke();
      }
    }
  }

  drawTank(cx, cy, unit, hullAngle, turretAngle, isSelected, isActive) {
    const ctx = this.ctx;
    const s = this.hexSize;
    const isAllies = unit.faction === 'Allies';
    const isHeavy = unit.unit_class === 'Heavy';
    const isScout = unit.unit_class === 'Scout';
    const isTD = unit.unit_class === 'TankDestroyer';
    const hasTurret = unit.has_turret !== false;

    // Anillo de selección
    if (isSelected) {
      this.drawHexPath(ctx, cx, cy, s - 2);
      ctx.strokeStyle = '#f2c14e';
      ctx.lineWidth = 2.8;
      ctx.stroke();
    }

    const hullColor = isAllies ? '#4b7346' : isHeavy ? '#6e6a5c' : isTD ? '#635e54' : '#5c6670';
    const hullBorder = isAllies ? '#253b22' : '#2d3136';
    const turretColor = isAllies ? '#5d8c57' : isHeavy ? '#858070' : '#717d8a';
    const hullLen = s * (isHeavy ? 0.94 : isScout ? 0.66 : isTD ? 0.86 : 0.82);
    const hullWid = s * (isHeavy ? 0.64 : isScout ? 0.44 : 0.54);

    // Chasis y orugas (rotados según hull_facing)
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(hullAngle);

    // Sombra
    ctx.fillStyle = 'rgba(0, 0, 0, 0.35)';
    ctx.fillRect(-hullLen / 2 + 2, -hullWid / 2 + 3, hullLen, hullWid);

    // Orugas izquierda y derecha
    const trackH = hullWid * 0.24;
    ctx.fillStyle = '#202428';
    ctx.fillRect(-hullLen * 0.54, -hullWid * 0.54, hullLen * 1.08, trackH);
    ctx.fillRect(-hullLen * 0.54, hullWid * 0.54 - trackH, hullLen * 1.08, trackH);

    // Cuerpo del chasis
    ctx.fillStyle = hullColor;
    ctx.strokeStyle = hullBorder;
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.roundRect(-hullLen / 2, -hullWid * 0.38, hullLen, hullWid * 0.76, isScout ? 5 : 3);
    ctx.fill();
    ctx.stroke();

    // Casamata fija para cazacarros sin torreta (ej. StuG III)
    if (!hasTurret) {
      const barrelLen = s * 0.84;
      ctx.fillStyle = '#24292e';
      ctx.fillRect(hullLen * 0.1, -s * 0.05, barrelLen * 0.82, s * 0.1);
      ctx.fillStyle = '#15181c';
      ctx.fillRect(hullLen * 0.1 + barrelLen * 0.72, -s * 0.075, s * 0.1, s * 0.15);

      ctx.fillStyle = turretColor;
      ctx.strokeStyle = hullBorder;
      ctx.lineWidth = 1.4;
      ctx.beginPath();
      ctx.roundRect(-hullLen * 0.26, -hullWid * 0.3, hullLen * 0.52, hullWid * 0.6, 2);
      ctx.fill();
      ctx.stroke();
    }

    // Indicador frontal del chasis (blindaje frontal)
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.55)';
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.moveTo(hullLen * 0.28, -hullWid * 0.2);
    ctx.lineTo(hullLen * 0.44, 0);
    ctx.lineTo(hullLen * 0.28, hullWid * 0.2);
    ctx.stroke();

    ctx.restore();

    // Torreta y cañón (rotados independientemente según turret_facing)
    if (hasTurret) {
      ctx.save();
      ctx.translate(cx, cy);
      ctx.rotate(turretAngle);

      const barrelLen = s * (isHeavy ? 0.78 : isTD ? 0.82 : isScout ? 0.52 : 0.66);
      ctx.fillStyle = '#2a2f34';
      ctx.fillRect(0, -s * 0.055, barrelLen, s * 0.11);
      ctx.fillStyle = '#181c20';
      ctx.fillRect(barrelLen - s * 0.1, -s * 0.08, s * 0.1, s * 0.16);

      const turretR = s * (isHeavy ? 0.25 : isScout ? 0.17 : 0.21);
      ctx.fillStyle = turretColor;
      ctx.strokeStyle = hullBorder;
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.arc(-s * 0.03, 0, turretR, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();

      ctx.fillStyle = isAllies ? 'rgba(255,255,255,0.85)' : 'rgba(22,22,22,0.85)';
      ctx.beginPath();
      ctx.arc(-s * 0.03, 0, s * 0.06, 0, Math.PI * 2);
      ctx.fill();

      ctx.restore();
    }

    // Insignia de Emboscada (Overwatch)
    if (unit.overwatch) {
      ctx.fillStyle = 'rgba(217, 164, 65, 0.92)';
      ctx.beginPath();
      ctx.arc(cx - s * 0.46, cy - s * 0.42, s * 0.22, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = '#161410';
      ctx.font = `800 ${Math.max(8, Math.round(s * 0.22))}px sans-serif`;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText('OW', cx - s * 0.46, cy - s * 0.42);
    }

    // Barra de vida
    const barW = s * 0.92;
    const barH = Math.max(4, s * 0.13);
    const barX = cx - barW / 2;
    const barY = cy + s * 0.48;
    const hpRatio = Math.max(0, unit.hp / unit.max_hp);

    ctx.fillStyle = 'rgba(0, 0, 0, 0.72)';
    ctx.fillRect(barX - 1, barY - 1, barW + 2, barH + 2);
    ctx.fillStyle = hpRatio > 0.5 ? '#55c57a' : hpRatio > 0.25 ? '#e8b339' : '#e05252';
    ctx.fillRect(barX, barY, barW * hpRatio, barH);

    // Puntos de acción (AP) para la facción activa
    if (isActive) {
      const pipR = Math.max(2.2, s * 0.07);
      const spacing = pipR * 2.8;
      const totalW = (unit.max_ap - 1) * spacing;
      const startX = cx - totalW / 2;
      const pipY = cy - s * 0.56;
      for (let i = 0; i < unit.max_ap; i++) {
        ctx.beginPath();
        ctx.arc(startX + i * spacing, pipY, pipR, 0, Math.PI * 2);
        ctx.fillStyle = i < unit.ap ? '#f2c14e' : 'rgba(255, 255, 255, 0.22)';
        ctx.fill();
      }
    }
  }

  drawWreck(cx, cy, hullFacing) {
    const ctx = this.ctx;
    const s = this.hexSize;
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(facingToAngle(hullFacing));
    ctx.fillStyle = 'rgba(24, 24, 24, 0.78)';
    ctx.fillRect(-s * 0.36, -s * 0.22, s * 0.72, s * 0.44);
    ctx.strokeStyle = '#5c3c2e';
    ctx.lineWidth = 1.4;
    ctx.strokeRect(-s * 0.36, -s * 0.22, s * 0.72, s * 0.44);
    ctx.restore();

    // Humo sutil
    ctx.fillStyle = 'rgba(50, 50, 50, 0.45)';
    ctx.beginPath();
    ctx.arc(cx + s * 0.08, cy - s * 0.08, s * 0.18, 0, Math.PI * 2);
    ctx.fill();
  }

  drawSmokeClouds(snapshot, now) {
    const smokes = snapshot.smokes || [];
    if (smokes.length === 0) return;
    const ctx = this.ctx;
    const s = this.hexSize;

    for (const smoke of smokes) {
      const { x, y } = hexToPixel(smoke.pos.q, smoke.pos.r, s, this.originX, this.originY);
      const drift = Math.sin(now * 0.0018 + smoke.pos.q * 1.3 + smoke.pos.r) * s * 0.06;
      const puffs = [
        { dx: -s * 0.26 + drift, dy: -s * 0.12, r: s * 0.42, a: 0.72 },
        { dx: s * 0.24 - drift, dy: -s * 0.08, r: s * 0.38, a: 0.68 },
        { dx: -s * 0.08 - drift * 0.6, dy: s * 0.2, r: s * 0.4, a: 0.66 },
        { dx: s * 0.14 + drift * 0.5, dy: s * 0.18, r: s * 0.34, a: 0.62 },
        { dx: 0, dy: 0, r: s * 0.46, a: 0.78 },
      ];

      for (const p of puffs) {
        ctx.beginPath();
        ctx.arc(x + p.dx, y + p.dy, p.r, 0, Math.PI * 2);
        ctx.fillStyle = `rgba(210, 220, 228, ${p.a})`;
        ctx.fill();
      }

      // Indicador de turnos restantes (ej. 2t / 1t)
      const fullTurns = Math.ceil((smoke.half_turns_left || 1) / 2);
      ctx.fillStyle = 'rgba(20, 26, 32, 0.78)';
      ctx.beginPath();
      ctx.arc(x, y, s * 0.24, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = '#e8f2fa';
      ctx.font = `700 ${Math.max(9, Math.round(s * 0.25))}px sans-serif`;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(`${fullTurns}t`, x, y);
    }
  }

  drawHoverAimPreview(snapshot, uiState) {
    if (uiState.selectedUnitId == null || !uiState.hoverHex || uiState.ammo === 'SMOKE') return;
    const target = uiState.attackable.find(
      (t) => t.q === uiState.hoverHex.q && t.r === uiState.hoverHex.r
    );
    if (!target) return;

    const attacker = snapshot.units.find((u) => u.id === uiState.selectedUnitId && u.hp > 0);
    if (!attacker) return;

    const ctx = this.ctx;
    const from = hexToPixel(attacker.pos.q, attacker.pos.r, this.hexSize, this.originX, this.originY);
    const to = hexToPixel(target.q, target.r, this.hexSize, this.originX, this.originY);

    // Línea punteada de puntería
    ctx.save();
    ctx.setLineDash([6, 5]);
    ctx.strokeStyle = uiState.ammo === 'HE' ? 'rgba(255, 165, 95, 0.9)' : 'rgba(255, 105, 105, 0.9)';
    ctx.lineWidth = 2.2;
    ctx.beginPath();
    ctx.moveTo(from.x, from.y);
    ctx.lineTo(to.x, to.y);
    ctx.stroke();
    ctx.restore();

    // Tarjeta flotante de vista previa de combate
    const zoneEs =
      target.hit_zone === 'Rear'
        ? 'Trasero'
        : target.hit_zone === 'Side'
          ? 'Lateral'
          : 'Frontal';
    const isHE = uiState.ammo === 'HE';
    const line1 = `${zoneEs} · Blindaje ${target.effective_armor} mm`;
    const line2 = isHE
      ? `HE: Daño seguro (sin rebote)`
      : `AP Pen ~${target.estimated_penetration} mm · ${target.pen_chance_pct}%${target.oblique ? ' (∠ oblicuo)' : ''}`;

    const boxW = 204;
    const boxH = 44;
    let bx = to.x - boxW / 2;
    let by = to.y - this.hexSize - boxH - 8;
    if (by < 10) by = to.y + this.hexSize + 10;
    bx = Math.max(10, Math.min(this.width - boxW - 10, bx));

    ctx.fillStyle = 'rgba(14, 18, 22, 0.93)';
    ctx.strokeStyle = isHE ? '#e0763c' : '#e05252';
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.roundRect(bx, by, boxW, boxH, 6);
    ctx.fill();
    ctx.stroke();

    ctx.textAlign = 'left';
    ctx.textBaseline = 'top';
    ctx.fillStyle = '#e6eaee';
    ctx.font = '700 11px sans-serif';
    ctx.fillText(line1, bx + 9, by + 7);
    ctx.fillStyle = isHE ? '#ffb88c' : target.pen_chance_pct >= 60 ? '#7ee098' : '#ffd166';
    ctx.font = '600 11px sans-serif';
    ctx.fillText(line2, bx + 9, by + 23);
  }

  drawEffects(animations, now) {
    const ctx = this.ctx;

    // Proyectiles activos
    for (const p of animations.projectiles) {
      if (now < p.start) continue;
      const t = Math.min(1, (now - p.start) / p.duration);
      const x = p.fromX + (p.toX - p.fromX) * t;
      const y = p.fromY + (p.toY - p.fromY) * t;
      const tailT = Math.max(0, t - 0.18);
      const tx = p.fromX + (p.toX - p.fromX) * tailT;
      const ty = p.fromY + (p.toY - p.fromY) * tailT;

      ctx.strokeStyle = '#ffdf75';
      ctx.lineWidth = 3;
      ctx.beginPath();
      ctx.moveTo(tx, ty);
      ctx.lineTo(x, y);
      ctx.stroke();

      ctx.fillStyle = '#ffffff';
      ctx.beginPath();
      ctx.arc(x, y, 3, 0, Math.PI * 2);
      ctx.fill();
    }

    // Explosiones / chispas
    for (const fx of animations.bursts) {
      if (now < fx.start) continue;
      const t = Math.min(1, (now - fx.start) / fx.duration);
      const alpha = 1 - t;
      const radius = this.hexSize * (fx.big ? 0.9 : 0.5) * (0.3 + t * 0.9);
      ctx.beginPath();
      ctx.arc(fx.x, fx.y, radius, 0, Math.PI * 2);
      ctx.fillStyle = fx.penetrated
        ? `rgba(255, 120, 40, ${alpha * 0.75})`
        : `rgba(245, 220, 120, ${alpha * 0.7})`;
      ctx.fill();
      ctx.strokeStyle = fx.penetrated
        ? `rgba(255, 210, 90, ${alpha})`
        : `rgba(255, 255, 255, ${alpha})`;
      ctx.lineWidth = 2;
      ctx.stroke();
    }

    // Texto flotante de daño o rebote
    for (const ft of animations.floatingTexts) {
      if (now < ft.start) continue;
      const t = Math.min(1, (now - ft.start) / ft.duration);
      const alpha = 1 - t;
      const y = ft.y - t * 34;
      ctx.font = '700 14px sans-serif';
      ctx.textAlign = 'center';
      ctx.fillStyle = `rgba(0, 0, 0, ${alpha * 0.8})`;
      ctx.fillText(ft.text, ft.x + 1, y + 1);
      ctx.fillStyle = ft.color.replace('ALPHA', alpha.toFixed(2));
      ctx.fillText(ft.text, ft.x, y);
    }
  }
}
