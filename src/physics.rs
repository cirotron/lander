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

//! Física de la nave, en unidades del mundo (metros, segundos, kilogramos).

/// Masa de la nave sin combustible, en kg.
pub const LANDER_MASS: f32 = 1000.0;
/// Combustible inicial, en kg.
pub const INITIAL_FUEL: f32 = 1000.0;
/// Empuje del motor principal, en N.
pub const MAIN_FORCE: f32 = 10_000.0;
/// Empuje de cada propulsor lateral, en N.
pub const SIDE_FORCE: f32 = 2000.0;
/// Consumo del motor principal, en kg/s.
pub const MAIN_BURN: f32 = 10.0;
/// Consumo de cada propulsor lateral, en kg/s.
pub const SIDE_BURN: f32 = 2.0;
/// Gravedad, en m/s².
pub const GRAVITY: f32 = 3.0;
/// Altitud inicial, en m.
pub const INITIAL_ALTITUDE: f32 = 1000.0;

/// Motores encendidos durante un paso.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    pub main: bool,
    /// Propulsor montado a la izquierda: empuja hacia la derecha.
    pub left: bool,
    /// Propulsor montado a la derecha: empuja hacia la izquierda.
    pub right: bool,
}

impl Input {
    pub fn any(self) -> bool {
        self.main || self.left || self.right
    }

    /// Motores encendidos en cualquiera de los dos.
    pub fn or(self, other: Self) -> Self {
        Self {
            main: self.main || other.main,
            left: self.left || other.left,
            right: self.right || other.right,
        }
    }
}

/// Estado físico de la nave. La posición es la del centro de su base.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lander {
    /// Distancia al centro del mapa, en m. Positiva hacia la derecha.
    pub x: f32,
    /// Altitud sobre la plataforma, en m.
    pub y: f32,
    pub vx: f32,
    /// Velocidad vertical, en m/s. Positiva hacia arriba.
    pub vy: f32,
    pub fuel: f32,
}

impl Default for Lander {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: INITIAL_ALTITUDE,
            vx: 0.0,
            vy: 0.0,
            fuel: INITIAL_FUEL,
        }
    }
}

impl Lander {
    /// Avanza `dt` segundos simulados con Euler semiimplícito.
    ///
    /// Igual que en el original, la masa es la previa al consumo y el último
    /// paso con combustible empuja completo.
    pub fn step(&mut self, dt: f32, input: Input) {
        let mass = LANDER_MASS + self.fuel;
        let mut ax = 0.0;
        let mut ay = -GRAVITY;
        if self.fuel > 0.0 {
            let mut burn = 0.0;
            if input.main {
                burn += MAIN_BURN;
                ay += MAIN_FORCE / mass;
            }
            if input.left {
                burn += SIDE_BURN;
                ax += SIDE_FORCE / mass;
            }
            if input.right {
                burn += SIDE_BURN;
                ax -= SIDE_FORCE / mass;
            }
            self.fuel = (self.fuel - burn * dt).max(0.0);
        }
        self.vx += ax * dt;
        self.vy += ay * dt;
        self.x += self.vx * dt;
        self.y += self.vy * dt;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.5;
    const MAIN: Input = Input {
        main: true,
        left: false,
        right: false,
    };
    const LEFT: Input = Input {
        main: false,
        left: true,
        right: false,
    };
    const RIGHT: Input = Input {
        main: false,
        left: false,
        right: true,
    };

    fn close(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    #[test]
    fn caida_libre() {
        let mut l = Lander::default();
        for _ in 0..20 {
            l.step(DT, Input::default());
        }
        // 10 s: v = -g·t; y = y0 - g·dt²·n(n+1)/2 (Euler semiimplícito).
        close(l.vy, -30.0);
        close(l.y, 1000.0 - 3.0 * 0.25 * 210.0);
        close(l.x, 0.0);
        close(l.vx, 0.0);
        close(l.fuel, INITIAL_FUEL);
    }

    #[test]
    fn caida_libre_desde_el_inicio_tarda_52_pasos() {
        let mut l = Lander::default();
        let mut steps = 0;
        while l.y > 0.0 {
            l.step(DT, Input::default());
            steps += 1;
        }
        assert_eq!(steps, 52);
        close(l.vy, -78.0);
    }

    #[test]
    fn consumo_de_cada_motor() {
        for (input, per_second) in [(MAIN, 10.0), (LEFT, 2.0), (RIGHT, 2.0)] {
            let mut l = Lander::default();
            l.step(DT, input);
            l.step(DT, input);
            close(l.fuel, INITIAL_FUEL - per_second);
        }
        let mut l = Lander::default();
        l.step(1.0, MAIN.or(LEFT).or(RIGHT));
        close(l.fuel, INITIAL_FUEL - 14.0);
    }

    #[test]
    fn el_combustible_no_baja_de_cero() {
        let mut l = Lander {
            fuel: 1.0,
            ..Lander::default()
        };
        l.step(DT, MAIN);
        assert_eq!(l.fuel, 0.0);
        // El último paso empuja completo.
        close(l.vy, (10_000.0 / 1001.0 - 3.0) * DT);
    }

    #[test]
    fn el_motor_principal_usa_la_masa_previa_al_consumo() {
        let mut l = Lander::default();
        l.step(DT, MAIN);
        close(l.vy, 1.0); // (10000 / 2000 - 3) · 0,5
        close(l.y, 1000.5);
    }

    #[test]
    fn cada_lateral_empuja_hacia_el_lado_opuesto() {
        let mut l = Lander::default();
        l.step(DT, LEFT);
        close(l.vx, 0.5);
        let mut l = Lander::default();
        l.step(DT, RIGHT);
        close(l.vx, -0.5);
        let mut l = Lander::default();
        l.step(DT, LEFT.or(RIGHT));
        close(l.vx, 0.0);
    }

    #[test]
    fn sin_combustible_no_hay_empuje() {
        let empty = Lander {
            fuel: 0.0,
            ..Lander::default()
        };
        let mut firing = empty;
        let mut idle = empty;
        for _ in 0..10 {
            firing.step(DT, MAIN.or(LEFT));
            idle.step(DT, Input::default());
        }
        assert_eq!(firing, idle);
        assert_eq!(firing.fuel, 0.0);
    }
}
