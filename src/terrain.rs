// Copyright 2011-2023 Mark Injerd
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.
//
// MODIFICADO en 2026: portado de Kotlin a Rust a partir de
// LanderViewModel.kt (https://github.com/pilot51/lander).

//! Generación del terreno y contacto con la nave.
//!
//! El terreno se genera en una grilla entera de 800 × 500, como el original, y
//! se guarda en metros: `x = 0` es el centro del mapa y `y = 0` la plataforma.

/// Ancho de la grilla.
pub const GRID_WIDTH: i32 = 800;
/// Alto de la grilla.
pub const GRID_HEIGHT: i32 = 500;
/// Ancho de la nave en la grilla.
pub const LANDER_WIDTH: i32 = 32;
/// Alto de la nave en la grilla.
pub const LANDER_HEIGHT: i32 = 30;
/// Cantidad de puntos del terreno, incluidos los extremos.
pub const POINTS: usize = 31;
/// Tramos planos de la plataforma.
pub const PAD_SEGMENTS: usize = 4;

/// Variación máxima de altura por paso.
const STEEPNESS: i32 = 25;
/// Altura máxima nominal. Como en el original, el primer punto puede empezar
/// hasta 4 unidades más arriba, y desde ahí el terreno puede seguir subiendo.
const MAX_HEIGHT: i32 = GRID_HEIGHT / 6;
const MIN_HEIGHT: i32 = 5;
/// Tope absoluto. El original no lo tiene: con la plataforma a 470 la escala
/// vertical se divide por cero. En la práctica ningún terreno llega.
const HEIGHT_CAP: i32 = 400;
/// Metros entre la plataforma y la nave tocando el borde superior.
const VISIBLE_ALTITUDE: f32 = 1200.0;

/// Generador SplitMix64: chico y con la misma secuencia en toda plataforma.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Entero en `0..bound`.
    ///
    /// # Panics
    ///
    /// Si `bound` no es positivo.
    pub fn below(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "bound debe ser positivo: {bound}");
        (((self.next_u64() >> 32) * bound as u64) >> 32) as i32
    }
}

/// Altura siguiente: baja `drop`, o rebota si así sale de los límites.
fn next_height(height: i32, drop: i32) -> i32 {
    let next = height - drop;
    if next > MIN_HEIGHT && next < MAX_HEIGHT {
        next
    } else {
        (height + drop).min(HEIGHT_CAP)
    }
}

/// Punto del terreno, en metros.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

/// Resultado de tocar el suelo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contact {
    /// Todo el ancho de la nave está sobre terreno a la misma altura.
    pub flat: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Terrain {
    points: Vec<Point>,
    pad_start: usize,
    metres_per_unit_x: f32,
    metres_per_unit_y: f32,
    floor: f32,
}

impl Terrain {
    /// Genera un terreno. La misma semilla da siempre el mismo resultado.
    pub fn generate(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let mut height = MIN_HEIGHT + rng.below(MAX_HEIGHT);
        let pad_start = rng.below((POINTS - PAD_SEGMENTS) as i32) as usize;
        let mut heights = [0; POINTS];
        for (i, slot) in heights.iter_mut().enumerate() {
            *slot = height;
            if !(pad_start..pad_start + PAD_SEGMENTS).contains(&i) {
                let drop = rng.below(2 * STEEPNESS) - STEEPNESS;
                height = next_height(height, drop);
            }
        }
        Self::from_heights(&heights, pad_start)
    }

    fn from_heights(heights: &[i32; POINTS], pad_start: usize) -> Self {
        let pad_height = heights[pad_start];
        let metres_per_unit_y =
            VISIBLE_ALTITUDE / (GRID_HEIGHT - pad_height - LANDER_HEIGHT) as f32;
        // En el original un metro horizontal ocupa el doble que uno vertical.
        let metres_per_unit_x = metres_per_unit_y / 2.0;
        let last = POINTS as i32 - 1;
        let points = heights
            .iter()
            .zip(0..)
            .map(|(&h, i)| {
                let x = i * (GRID_WIDTH / last) + i * (GRID_WIDTH % last) / last;
                Point {
                    x: (x - GRID_WIDTH / 2) as f32 * metres_per_unit_x,
                    y: (h - pad_height) as f32 * metres_per_unit_y,
                }
            })
            .collect();
        Self {
            points,
            pad_start,
            metres_per_unit_x,
            metres_per_unit_y,
            floor: -pad_height as f32 * metres_per_unit_y,
        }
    }

    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// Extremos de la plataforma.
    pub fn pad(&self) -> (Point, Point) {
        (
            self.points[self.pad_start],
            self.points[self.pad_start + PAD_SEGMENTS],
        )
    }

    /// Metros por unidad de la grilla, en horizontal y en vertical.
    pub fn scale(&self) -> (f32, f32) {
        (self.metres_per_unit_x, self.metres_per_unit_y)
    }

    /// Altura del borde inferior del mapa.
    pub fn floor(&self) -> f32 {
        self.floor
    }

    /// Altura del terreno en `x`, o `None` fuera del mapa.
    pub fn height_at(&self, x: f32) -> Option<f32> {
        self.points.windows(2).find_map(|w| {
            let (a, b) = (w[0], w[1]);
            (a.x <= x && x <= b.x).then(|| a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x))
        })
    }

    /// Altura a la que queda apoyada una nave que tocó en `(x, y)`.
    ///
    /// Si su centro está fuera del mapa se queda donde chocó, sin pasar del
    /// extremo del terreno ni del fondo.
    pub fn rest_height(&self, x: f32, y: f32) -> f32 {
        self.height_at(x).unwrap_or_else(|| {
            let edge = if x < 0.0 { 0 } else { POINTS - 1 };
            y.clamp(self.floor, self.points[edge].y)
        })
    }

    /// Contacto de una nave con el centro de su base en `(x, y)`.
    ///
    /// El original da por tocado un vértice a una unidad de distancia. Acá esa
    /// tolerancia no vale si la nave sube (`rising`): tiene que tocar de verdad.
    pub fn contact(&self, x: f32, y: f32, rising: bool) -> Option<Contact> {
        let tolerance = if rising { 0.0 } else { self.metres_per_unit_y };
        let half = (LANDER_WIDTH / 2) as f32 * self.metres_per_unit_x;
        let (left, right) = (x - half, x + half);
        let edges = [self.height_at(left), self.height_at(right)];
        let under = || {
            self.points
                .iter()
                .filter(|p| left <= p.x && p.x <= right)
                .map(|p| p.y)
        };

        let touching = y <= self.floor
            || edges.iter().flatten().any(|&h| y <= h)
            || under().any(|h| y <= h + tolerance);
        touching.then(|| Contact {
            flat: match (edges, under().next()) {
                // La nave es más ancha que un tramo: siempre hay un vértice.
                // Media unidad equivale al redondeo a píxel del original.
                ([Some(l), Some(r)], Some(level)) => [l, r]
                    .into_iter()
                    .chain(under())
                    .all(|h| (h - level).abs() < self.metres_per_unit_y / 2.0),
                _ => false,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Alturas en unidades de la grilla, desde el borde inferior.
    fn grid_heights(t: &Terrain) -> Vec<i32> {
        let base = t.floor() / t.scale().1;
        t.points()
            .iter()
            .map(|p| (p.y / t.scale().1 - base).round() as i32)
            .collect()
    }

    fn slope() -> Terrain {
        let mut heights = [10; POINTS];
        for (i, h) in heights.iter_mut().enumerate().skip(10) {
            *h = 10 + 2 * (i as i32 - 10);
        }
        Terrain::from_heights(&heights, 0)
    }

    #[test]
    fn misma_semilla_mismo_terreno() {
        for seed in 0..100 {
            assert_eq!(Terrain::generate(seed), Terrain::generate(seed));
        }
        assert_ne!(Terrain::generate(1), Terrain::generate(2));
    }

    #[test]
    fn secuencia_fija_del_generador() {
        // Valores de referencia publicados de SplitMix64 con semilla 0.
        let mut rng = Rng::new(0);
        assert_eq!(rng.next_u64(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(rng.next_u64(), 0x6E78_9E6A_A1B9_65F4);
    }

    #[test]
    #[should_panic(expected = "bound debe ser positivo")]
    fn el_generador_rechaza_limites_no_positivos() {
        Rng::new(0).below(0);
    }

    #[test]
    fn solo_supera_el_maximo_si_empieza_por_encima() {
        for seed in 0..20_000 {
            let h = grid_heights(&Terrain::generate(seed));
            assert!(h[0] <= MAX_HEIGHT + 4);
            if h[0] <= MAX_HEIGHT {
                assert!(h.iter().all(|&h| h <= MAX_HEIGHT), "semilla {seed}");
            }
        }
    }

    #[test]
    fn pasos_y_rebotes() {
        assert_eq!(next_height(40, 10), 30);
        assert_eq!(next_height(40, -25), 65);
        assert_eq!(next_height(10, 24), 34); // Rebota abajo.
        assert_eq!(next_height(80, -25), 55); // Rebota arriba.
        assert_eq!(next_height(115, 24), 139); // Sigue subiendo.
    }

    #[test]
    fn el_tope_mantiene_la_escala_finita() {
        let mut height = MAX_HEIGHT + 4;
        for drop in [4, 8, 16].into_iter().chain([24; 30]) {
            height = next_height(height, drop);
        }
        assert_eq!(height, HEIGHT_CAP);
        let t = Terrain::from_heights(&[height; POINTS], 0);
        assert!(t.scale().1.is_finite() && t.scale().1 > 0.0);
        assert!(t.points().iter().all(|p| p.x.is_finite() && p.y == 0.0));
    }

    #[test]
    fn forma_del_terreno() {
        for seed in 0..5000 {
            let t = Terrain::generate(seed);
            let h = grid_heights(&t);
            assert_eq!(h.len(), 31);
            assert!(h.iter().all(|&h| h >= MIN_HEIGHT), "semilla {seed}");
            assert!(h.windows(2).all(|w| (w[1] - w[0]).abs() <= STEEPNESS));
            let pad = &h[t.pad_start..=t.pad_start + PAD_SEGMENTS];
            assert!(pad.iter().all(|&p| p == pad[0]));
            assert_eq!(t.pad().0.y, 0.0);
            assert_eq!(t.pad().1.y, 0.0);
        }
    }

    #[test]
    fn la_plataforma_aparece_en_todas_las_posiciones() {
        let mut seen = [false; POINTS - PAD_SEGMENTS];
        for seed in 0..5000 {
            seen[Terrain::generate(seed).pad_start] = true;
        }
        assert!(seen.iter().all(|&s| s));
    }

    #[test]
    fn el_terreno_cubre_el_ancho_del_mapa() {
        let t = Terrain::generate(7);
        let half = 400.0 * t.scale().0;
        assert_eq!(t.points()[0].x, -half);
        assert_eq!(t.points()[POINTS - 1].x, half);
        assert_eq!(t.height_at(half + 1.0), None);
    }

    #[test]
    fn contacto_plano_en_la_plataforma() {
        for seed in 0..500 {
            let t = Terrain::generate(seed);
            let (a, b) = t.pad();
            let x = (a.x + b.x) / 2.0;
            assert_eq!(t.contact(x, 10.0, false), None);
            assert_eq!(t.contact(x, 0.0, false), Some(Contact { flat: true }));
        }
    }

    #[test]
    fn contacto_en_pendiente_no_es_plano() {
        let t = slope();
        let x = t.points()[20].x;
        let y = t.height_at(x).unwrap();
        assert_eq!(t.contact(x, y, false), Some(Contact { flat: false }));
    }

    #[test]
    fn terreno_plano_fuera_de_la_plataforma_tambien_vale() {
        let t = slope(); // Plataforma en 0..=4, plano hasta el punto 10.
        let x = t.points()[7].x;
        assert_eq!(t.contact(x, 0.0, false), Some(Contact { flat: true }));
    }

    #[test]
    fn fuera_del_mapa_solo_se_toca_el_fondo_y_nunca_es_plano() {
        let t = slope();
        let x = t.points()[0].x - 200.0;
        assert_eq!(t.contact(x, t.floor() + 1.0, false), None);
        assert_eq!(
            t.contact(x, t.floor(), false),
            Some(Contact { flat: false })
        );
        // A caballo del borde tampoco.
        let edge = t.points()[0].x;
        assert_eq!(t.contact(edge, 0.0, false), Some(Contact { flat: false }));
    }

    #[test]
    fn la_tolerancia_no_vale_al_subir() {
        let t = slope();
        let x = t.points()[2].x;
        let near = t.scale().1 * 0.9;
        assert!(t.contact(x, near, false).is_some());
        assert!(t.contact(x, near, true).is_none());
        assert!(t.contact(x, 0.0, true).is_some());
    }

    #[test]
    fn altura_de_reposo_fuera_del_mapa() {
        let t = slope();
        let (first, last) = (t.points()[0], t.points()[POINTS - 1]);
        for (p, side) in [(first, -1.0), (last, 1.0)] {
            let x = p.x + side * 5.0;
            assert_eq!(t.rest_height(x, p.y + 1.0), p.y);
            assert_eq!(t.rest_height(x, p.y - 10.0), p.y - 10.0);
            assert_eq!(t.rest_height(x, t.floor() - 30.0), t.floor());
        }
    }
}
