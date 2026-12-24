export const SQRT3 = Math.sqrt(3);

/**
 * Convierte coordenadas axiales pointy-top (q, r) a centro en píxeles (x, y).
 */
export function hexToPixel(q, r, size, originX, originY) {
  const x = originX + size * SQRT3 * (q + r / 2);
  const y = originY + size * 1.5 * r;
  return { x, y };
}

/**
 * Convierte coordenadas en píxeles (x, y) a coordenadas axiales (q, r) redondeadas.
 */
export function pixelToHex(px, py, size, originX, originY) {
  const x = px - originX;
  const y = py - originY;
  const fq = ((SQRT3 / 3) * x - (1 / 3) * y) / size;
  const fr = ((2 / 3) * y) / size;
  return axialRound(fq, fr);
}

export function axialRound(fq, fr) {
  const fs = -fq - fr;
  let q = Math.round(fq);
  let r = Math.round(fr);
  const s = Math.round(fs);

  const qDiff = Math.abs(q - fq);
  const rDiff = Math.abs(r - fr);
  const sDiff = Math.abs(s - fs);

  if (qDiff > rDiff && qDiff > sDiff) {
    q = -r - s;
  } else if (rDiff > sDiff) {
    r = -q - s;
  }
  return { q, r };
}

/**
 * Devuelve los 6 vértices de un hexágono pointy-top centrado en (cx, cy).
 */
export function hexCorners(cx, cy, size) {
  const corners = [];
  for (let i = 0; i < 6; i++) {
    const angle = (Math.PI / 180) * (60 * i - 30);
    corners.push({
      x: cx + size * Math.cos(angle),
      y: cy + size * Math.sin(angle),
    });
  }
  return corners;
}

/**
 * Convierte la orientación discreta (0..5) de Rust a ángulo en radianes en Canvas.
 * 0 = Este (0 rad), 1 = NE (-PI/3), 2 = NW (-2PI/3), 3 = W (PI), 4 = SW (+2PI/3), 5 = SE (+PI/3).
 */
export function facingToAngle(facing) {
  return -((facing % 6) * Math.PI) / 3;
}

export function hexKey(q, r) {
  return `${q},${r}`;
}

export function hexDistance(a, b) {
  const dq = Math.abs(a.q - b.q);
  const dr = Math.abs(a.r - b.r);
  const ds = Math.abs((-a.q - a.r) - (-b.q - b.r));
  return (dq + dr + ds) / 2;
}
