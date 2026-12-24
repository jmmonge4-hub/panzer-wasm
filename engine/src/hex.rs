use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Coordenadas axiales (q, r) para hexágonos pointy-top.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Hex {
    pub q: i32,
    pub r: i32,
}

/// 6 direcciones cardinales para hexágonos pointy-top en sentido antihorario desde el Este:
/// 0: Este, 1: Noreste, 2: Noroeste, 3: Oeste, 4: Suroeste, 5: Sureste.
pub const DIRECTIONS: [Hex; 6] = [
    Hex { q: 1, r: 0 },   // 0: E
    Hex { q: 1, r: -1 },  // 1: NE
    Hex { q: 0, r: -1 },  // 2: NW
    Hex { q: -1, r: 0 },  // 3: W
    Hex { q: -1, r: 1 },  // 4: SW
    Hex { q: 0, r: 1 },   // 5: SE
];

impl Hex {
    pub const fn new(q: i32, r: i32) -> Self {
        Self { q, r }
    }

    /// Convierte coordenadas rectangulares (col, row) en disposición odd-r a axiales (q, r).
    pub const fn from_offset(col: i32, row: i32) -> Self {
        let q = col - (row - (row & 1)) / 2;
        Self { q, r: row }
    }

    /// Tercera coordenada cúbica s = -q - r.
    pub const fn s(self) -> i32 {
        -self.q - self.r
    }

    pub fn neighbor(self, dir: u8) -> Self {
        let d = DIRECTIONS[(dir % 6) as usize];
        Self {
            q: self.q + d.q,
            r: self.r + d.r,
        }
    }

    pub fn neighbors(self) -> [Self; 6] {
        [
            self.neighbor(0),
            self.neighbor(1),
            self.neighbor(2),
            self.neighbor(3),
            self.neighbor(4),
            self.neighbor(5),
        ]
    }

    /// Distancia en pasos hexagonales entre dos celdas.
    pub fn distance(self, other: Self) -> u32 {
        let dq = (self.q - other.q).abs();
        let dr = (self.r - other.r).abs();
        let ds = (self.s() - other.s()).abs();
        ((dq + dr + ds) / 2) as u32
    }

    /// Calcula la dirección discreta (0..5) más cercana desde `self` hacia `target`.
    pub fn direction_to(self, target: Self) -> u8 {
        if self == target {
            return 0;
        }
        let dq = (target.q - self.q) as f64;
        let dr = (target.r - self.r) as f64;
        // Vector en espacio de pantalla pointy-top (x derecha, y abajo)
        let dx = 3.0_f64.sqrt() * (dq + dr / 2.0);
        let dy = 1.5 * dr;
        // Ángulo: dir 0 = 0, dir 1 = -60°, dir 2 = -120°, dir 3 = 180°, dir 4 = +120°, dir 5 = +60°
        let angle = (-dy).atan2(dx); // sentido antihorario desde +X
        let sector = (angle / (PI / 3.0)).round() as i32;
        sector.rem_euclid(6) as u8
    }

    /// Devuelve los hexágonos en línea recta entre `self` y `target` (para Línea de Visión).
    #[allow(dead_code)]
    pub fn line_to(self, target: Self) -> Vec<Self> {
        let n = self.distance(target);
        if n == 0 {
            return vec![self];
        }
        let mut results = Vec::with_capacity((n + 1) as usize);
        for i in 0..=n {
            let t = (i as f64) / (n as f64);
            let q = lerp(self.q as f64 + 1e-6, target.q as f64 + 1e-6, t);
            let r = lerp(self.r as f64 + 1e-6, target.r as f64 + 1e-6, t);
            let s = lerp(self.s() as f64 - 2e-6, target.s() as f64 - 2e-6, t);
            results.push(cube_round(q, r, s));
        }
        results
    }
}

#[allow(dead_code)]
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[allow(dead_code)]
fn cube_round(fq: f64, fr: f64, fs: f64) -> Hex {
    let mut q = fq.round();
    let mut r = fr.round();
    let s = fs.round();

    let q_diff = (q - fq).abs();
    let r_diff = (r - fr).abs();
    let s_diff = (s - fs).abs();

    if q_diff > r_diff && q_diff > s_diff {
        q = -r - s;
    } else if r_diff > s_diff {
        r = -q - s;
    }
    Hex::new(q as i32, r as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_distance_and_neighbors() {
        let origin = Hex::new(0, 0);
        for dir in 0..6 {
            let n = origin.neighbor(dir);
            assert_eq!(origin.distance(n), 1);
            assert_eq!(origin.direction_to(n), dir);
        }
        assert_eq!(Hex::new(0, 0).distance(Hex::new(2, -1)), 2);
    }

    #[test]
    fn test_line_to() {
        let line = Hex::new(0, 0).line_to(Hex::new(3, 0));
        assert_eq!(line.len(), 4);
        assert_eq!(line[0], Hex::new(0, 0));
        assert_eq!(line[3], Hex::new(3, 0));
    }
}
