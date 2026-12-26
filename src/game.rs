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
// LanderViewModel.kt y messages.properties (https://github.com/pilot51/lander).

//! Máquina de estados de la partida y reloj de paso fijo.

use crate::physics::{Input, Lander};
use crate::terrain::{Rng, Terrain};

/// Segundos simulados por paso, como el `dt` del original.
pub const STEP: f32 = 0.5;
/// Segundos simulados por segundo real. El port en Kotlin corre nominalmente
/// a 10×; su calibración, que nunca se ejecuta, apuntaba a 7,5×.
pub const TIME_SCALE: f32 = 10.0;
/// Segundos reales por paso.
pub const TICK: f32 = STEP / TIME_SCALE;
/// Tope de tiempo real por cuadro, para no saltar tras una pausa larga.
const MAX_FRAME: f32 = 0.25;

/// Velocidad horizontal máxima al aterrizar, en m/s.
pub const MAX_LANDING_VX: f32 = 1.0;
/// Velocidad vertical máxima al aterrizar, en m/s.
pub const MAX_LANDING_VY: f32 = 10.0;
pub const MAX_ALTITUDE: f32 = 5000.0;
pub const MIN_ALTITUDE: f32 = -500.0;
pub const MAX_DISTANCE: f32 = 1000.0;

/// Pasos de la animación de choque: rotura, explosión y fuego.
pub const BREAK_TICKS: u32 = 3;
pub const BLAST_TICKS: u32 = 20;
pub const FIRE_TICKS: u32 = 12;
pub const CRASH_TICKS: u32 = BREAK_TICKS + BLAST_TICKS + FIRE_TICKS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashReason {
    VerticalSpeed,
    HorizontalSpeed,
    UnevenGround,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Espera la primera tecla.
    Waiting,
    Flying,
    Landed,
    /// `ticks` cuenta los pasos de animación ya mostrados.
    Crashed {
        reason: CrashReason,
        ticks: u32,
    },
    OutOfRange,
}

/// Traduce las flechas a motores.
///
/// Cada flecha enciende el propulsor de su lado, que empuja la nave hacia el
/// contrario. `inverted` los intercambia: la nave va hacia donde apunta la flecha.
pub fn map_keys(down: bool, left: bool, right: bool, inverted: bool) -> Input {
    let (left, right) = if inverted {
        (right, left)
    } else {
        (left, right)
    };
    Input {
        main: down,
        left,
        right,
    }
}

/// Semilla para un terreno nuevo: la del reloj o, si no supera a la anterior, la
/// siguiente. Nunca repite la anterior, aunque el reloj tenga poca precisión.
pub fn next_seed(previous: u64, clock: u64) -> u64 {
    if clock > previous {
        clock
    } else {
        previous.wrapping_add(1)
    }
}

pub struct Game {
    pub terrain: Terrain,
    pub lander: Lander,
    pub state: State,
    previous: Lander,
    accumulator: f32,
    /// Motores a aplicar en el próximo paso, incluidos los toques cortos.
    pending: Input,
    /// Motores que empujaron en el último paso.
    last_input: Input,
    rng: Rng,
    message_variant: usize,
}

impl Game {
    pub fn new(seed: u64) -> Self {
        Self {
            terrain: Terrain::generate(seed),
            lander: Lander::default(),
            state: State::Waiting,
            previous: Lander::default(),
            accumulator: 0.0,
            pending: Input::default(),
            last_input: Input::default(),
            rng: Rng::new(!seed),
            message_variant: 0,
        }
    }

    /// Repite la partida con el mismo terreno.
    pub fn restart(&mut self) {
        self.lander = Lander::default();
        self.previous = self.lander;
        self.state = State::Waiting;
        self.accumulator = 0.0;
        self.pending = Input::default();
        self.last_input = Input::default();
    }

    /// Avanza `real_dt` segundos reales.
    ///
    /// `held` son los motores apretados y `pressed` los que se apretaron en este
    /// cuadro. Solo `pressed` arranca la partida, así una tecla que quedó
    /// apretada de la anterior no la inicia sola. Un `real_dt` no finito cuenta
    /// como cero.
    pub fn advance(&mut self, real_dt: f32, held: Input, pressed: Input) {
        match self.state {
            State::Waiting => {
                if pressed.any() {
                    self.state = State::Flying;
                    self.pending = pressed;
                }
                return;
            }
            State::Landed | State::OutOfRange => return,
            // Un choque sigue avanzando por la animación.
            State::Flying | State::Crashed { .. } => {}
        }
        // Solo `pressed`: guardar también `held` sumaría un paso al soltar.
        self.pending = self.pending.or(pressed);
        if real_dt.is_finite() {
            self.accumulator += real_dt.clamp(0.0, MAX_FRAME);
        }
        while self.accumulator >= TICK {
            self.accumulator -= TICK;
            let input = std::mem::take(&mut self.pending).or(held);
            self.last_input = self.if_fuelled(input);
            self.tick(input);
        }
    }

    fn tick(&mut self, input: Input) {
        match &mut self.state {
            State::Flying => {
                self.previous = self.lander;
                self.lander.step(STEP, input);
                self.check_end();
            }
            State::Crashed { ticks, .. } => *ticks = (*ticks + 1).min(CRASH_TICKS),
            State::Waiting | State::Landed | State::OutOfRange => {}
        }
    }

    fn check_end(&mut self) {
        let l = &mut self.lander;
        if let Some(contact) = self.terrain.contact(l.x, l.y, l.vy > 0.0) {
            self.state = if l.vy.abs() > MAX_LANDING_VY {
                self.message_variant = self.rng.below(3) as usize;
                crashed(CrashReason::VerticalSpeed)
            } else if l.vx.abs() > MAX_LANDING_VX {
                crashed(CrashReason::HorizontalSpeed)
            } else if !contact.flat {
                crashed(CrashReason::UnevenGround)
            } else {
                State::Landed
            };
            // El contacto puede darse por debajo del suelo, al terminar el paso, o
            // por encima, con una pata en una pendiente: se la apoya en la superficie.
            l.y = self.terrain.rest_height(l.x, l.y);
        } else if l.y > MAX_ALTITUDE || l.y < MIN_ALTITUDE || l.x.abs() > MAX_DISTANCE {
            self.state = State::OutOfRange;
        }
    }

    /// Motores a dibujar: los que empujaron en el paso en pantalla, aunque haya
    /// vaciado el tanque, y los que esperan el próximo. Así la llama de un toque
    /// corto se ve desde que se aprieta hasta que termina el paso que encendió.
    /// Fuera del vuelo no hay ninguno.
    pub fn firing(&self) -> Input {
        if self.state != State::Flying {
            return Input::default();
        }
        self.last_input.or(self.if_fuelled(self.pending))
    }

    /// `input`, o ningún motor si el tanque está vacío.
    fn if_fuelled(&self, input: Input) -> Input {
        if self.lander.fuel > 0.0 {
            input
        } else {
            Input::default()
        }
    }

    /// Nave a dibujar, interpolada entre los dos últimos pasos.
    pub fn view(&self) -> Lander {
        if self.state != State::Flying {
            return self.lander;
        }
        let t = self.accumulator / TICK;
        let lerp = |a: f32, b: f32| a + (b - a) * t;
        Lander {
            x: lerp(self.previous.x, self.lander.x),
            y: lerp(self.previous.y, self.lander.y),
            ..self.lander
        }
    }

    /// Título y mensaje finales. En un choque aparecen al terminar la animación.
    pub fn result(&self) -> Option<(&'static str, &'static str)> {
        match self.state {
            State::Waiting | State::Flying => None,
            State::Landed => Some(("¡Felicitaciones!", "Aterrizaste a salvo.")),
            State::OutOfRange => Some((
                "¡Nave perdida!",
                "Estás fuera del alcance del módulo de comando y te dan por perdido.",
            )),
            State::Crashed { ticks, .. } if ticks < CRASH_TICKS => None,
            State::Crashed { reason, .. } => Some((
                "¡CHOQUE!",
                match reason {
                    CrashReason::VerticalSpeed => [
                        "Demasiada velocidad vertical. Tenés que bajar a 10 m/s o menos.",
                        "Demasiada velocidad vertical. ¡Lindo cráter! Se nota el entrenamiento.",
                        "Demasiada velocidad vertical. Cavaste un pozo hasta mitad de camino a Clavius.",
                    ][self.message_variant],
                    CrashReason::HorizontalSpeed => {
                        "Demasiada velocidad horizontal. No puede pasar de 1 m/s."
                    }
                    CrashReason::UnevenGround => {
                        "Le erraste al lugar de aterrizaje. Tenés que apoyar en terreno plano."
                    }
                },
            )),
        }
    }
}

fn crashed(reason: CrashReason) -> State {
    State::Crashed { reason, ticks: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Input = Input {
        main: false,
        left: false,
        right: false,
    };
    const MAIN: Input = Input {
        main: true,
        left: false,
        right: false,
    };

    /// Partida en vuelo con la nave a punto de tocar el centro de la plataforma.
    fn above_pad(vx: f32, vy: f32) -> Game {
        let mut g = Game::new(3);
        let (a, b) = g.terrain.pad();
        g.state = State::Flying;
        g.lander = Lander {
            x: (a.x + b.x) / 2.0,
            y: 0.1,
            vx,
            vy,
            fuel: 0.0,
        };
        g
    }

    fn reason(g: &Game) -> CrashReason {
        match g.state {
            State::Crashed { reason, .. } => reason,
            other => panic!("se esperaba un choque: {other:?}"),
        }
    }

    #[test]
    fn arranca_con_la_primera_tecla() {
        let mut g = Game::new(1);
        g.advance(1.0, NONE, NONE);
        assert_eq!(g.state, State::Waiting);
        // Una tecla que ya venía apretada no arranca.
        g.advance(1.0, MAIN, NONE);
        assert_eq!(g.state, State::Waiting);
        assert_eq!(g.lander, Lander::default());
        g.advance(0.016, MAIN, MAIN);
        assert_eq!(g.state, State::Flying);
        // Esa primera tecla ya cuenta, aunque se suelte enseguida.
        g.advance(TICK, NONE, NONE);
        assert_eq!(g.lander.vy, 1.0);
        g.advance(TICK, NONE, NONE);
        assert_eq!(g.lander.vy, -0.5);
    }

    #[test]
    fn un_toque_mas_corto_que_un_paso_no_se_pierde() {
        let mut g = Game::new(1);
        g.advance(0.0, MAIN, MAIN);
        g.advance(TICK, NONE, NONE);
        let fuel = g.lander.fuel;
        g.advance(0.01, MAIN, MAIN);
        for _ in 0..12 {
            g.advance(0.01, NONE, NONE);
        }
        assert_eq!(g.lander.fuel, fuel - 5.0);
    }

    #[test]
    fn soltar_despues_de_un_paso_no_enciende_otro() {
        // Cuadros de 10 ms desfasados del paso: (cuadros apretada, pasos).
        for (frames, steps) in [(1, 1), (3, 1), (10, 2), (50, 10)] {
            for phase in [0.002, 0.012, 0.022, 0.032, 0.042] {
                let mut g = Game::new(1);
                g.state = State::Flying;
                g.advance(phase, NONE, NONE);
                for i in 0..frames {
                    g.advance(0.01, MAIN, if i == 0 { MAIN } else { NONE });
                }
                for _ in 0..12 {
                    g.advance(0.01, NONE, NONE);
                }
                let burnt = 1000.0 - g.lander.fuel;
                assert_eq!(burnt, 5.0 * steps as f32, "{frames} cuadros, fase {phase}");
            }
        }
    }

    #[test]
    fn la_llama_de_un_toque_corto_dura_hasta_que_actua() {
        let mut g = Game::new(1);
        g.state = State::Flying;
        g.advance(0.005, NONE, NONE);
        assert_eq!(g.firing(), NONE);
        g.advance(0.01, MAIN, MAIN);
        for _ in 0..8 {
            // Llega a los 95 ms: el paso de los 50 ya encendió el motor.
            assert_eq!(g.firing(), MAIN);
            g.advance(0.01, NONE, NONE);
        }
        assert_eq!(g.lander.fuel, 995.0);
        g.advance(0.01, NONE, NONE);
        assert_eq!(g.firing(), NONE);
        g.advance(0.0, MAIN, MAIN);
        g.restart();
        assert_eq!(g.firing(), NONE);
    }

    #[test]
    fn la_llama_se_ve_en_el_paso_que_vacia_el_tanque() {
        let mut g = Game::new(1);
        g.state = State::Flying;
        g.lander.fuel = 4.0;
        g.advance(0.06, MAIN, MAIN);
        assert_eq!(g.lander.fuel, 0.0);
        assert!(g.lander.vy > 0.0);
        assert_eq!(g.firing(), MAIN);
        // Con el tanque ya vacío no hay llama, aunque se siga apretando.
        g.advance(TICK, MAIN, MAIN);
        assert_eq!(g.firing(), NONE);
    }

    #[test]
    fn invertir_con_un_lateral_apretado_no_muestra_los_dos() {
        let mut g = Game::new(1);
        g.state = State::Flying;
        let before = map_keys(false, true, false, false);
        let after = map_keys(false, true, false, true);
        g.advance(0.06, before, before);
        g.advance(0.01, after, NONE);
        assert_eq!(g.firing(), before);
        g.advance(TICK, after, NONE);
        assert_eq!(g.firing(), after);
    }

    #[test]
    fn al_terminar_no_quedan_motores_encendidos() {
        let mut lost = above_pad(0.0, 0.0);
        lost.lander.y = 5001.0;
        for mut g in [above_pad(0.0, 0.0), above_pad(0.0, -50.0), lost] {
            g.lander.fuel = 500.0;
            g.advance(TICK, NONE, NONE);
            assert_ne!(g.state, State::Flying);
            let end = g.lander;
            for _ in 0..60 {
                g.advance(TICK, MAIN, MAIN);
                assert_eq!(g.firing(), NONE);
            }
            assert_eq!(g.lander, end);
        }
    }

    #[test]
    fn la_semilla_nueva_nunca_repite_la_anterior() {
        assert_eq!(next_seed(100, 250), 250);
        // Reloj detenido: tampoco alterna entre dos terrenos.
        let second = next_seed(100, 100);
        let third = next_seed(second, 100);
        assert_eq!((second, third), (101, 102));
        assert_ne!(next_seed(u64::MAX, u64::MAX), u64::MAX);
    }

    #[test]
    fn un_tiempo_no_finito_no_congela_la_partida() {
        let mut g = Game::new(1);
        g.state = State::Flying;
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            g.advance(bad, NONE, NONE);
        }
        assert_eq!(g.lander, Lander::default());
        g.advance(TICK, NONE, NONE);
        assert_eq!(g.lander.vy, -1.5);
        assert!(g.view().y.is_finite());
    }

    #[test]
    fn la_fisica_no_depende_de_los_fps() {
        let run = |fps: f32| {
            let mut g = Game::new(1);
            g.advance(0.0, MAIN, MAIN);
            for _ in 0..(2.02 * fps).round() as u32 {
                g.advance(1.0 / fps, MAIN, NONE);
            }
            g.lander
        };
        let expected = run(60.0);
        assert_eq!(expected.fuel, 1000.0 - 40.0 * 5.0);
        for fps in [25.0, 50.0, 100.0, 144.0, 240.0] {
            assert_eq!(run(fps), expected, "{fps} FPS");
        }
    }

    #[test]
    fn un_segundo_real_son_diez_simulados() {
        let mut g = Game::new(1);
        g.state = State::Flying;
        for _ in 0..101 {
            g.advance(0.01, NONE, NONE);
        }
        assert_eq!(g.lander.vy, -30.0);
    }

    #[test]
    fn aterrizaje_correcto() {
        // Con -8,5 y un paso de gravedad (-1,5) llega justo a -10: vale.
        for (vx, vy) in [(0.0, 0.0), (1.0, -8.5), (-1.0, -8.5)] {
            let mut g = above_pad(vx, vy);
            g.tick(NONE);
            assert_eq!(g.state, State::Landed);
            assert_eq!(g.lander.y, 0.0);
            assert_eq!(g.result().unwrap().0, "¡Felicitaciones!");
        }
    }

    #[test]
    fn choque_por_velocidad_vertical() {
        let mut g = above_pad(0.0, -8.6);
        g.tick(NONE);
        assert_eq!(reason(&g), CrashReason::VerticalSpeed);
    }

    #[test]
    fn choque_por_velocidad_horizontal() {
        for vx in [1.1, -1.1] {
            let mut g = above_pad(vx, 0.0);
            g.tick(NONE);
            assert_eq!(reason(&g), CrashReason::HorizontalSpeed);
        }
    }

    #[test]
    fn choque_por_terreno_no_plano() {
        let mut g = above_pad(0.0, 0.0);
        g.lander.x = g.terrain.points()[0].x; // A caballo del borde del mapa.
        g.lander.y = g.terrain.points()[0].y;
        g.tick(NONE);
        assert_eq!(reason(&g), CrashReason::UnevenGround);
    }

    #[test]
    fn la_velocidad_vertical_tiene_prioridad_como_motivo() {
        let mut g = above_pad(5.0, -50.0);
        g.tick(NONE);
        assert_eq!(reason(&g), CrashReason::VerticalSpeed);
    }

    #[test]
    fn tocar_el_fondo_fuera_del_mapa_es_choque() {
        let mut g = above_pad(0.0, 0.0);
        g.lander.x = 900.0;
        g.lander.y = g.terrain.floor();
        g.tick(NONE);
        assert_eq!(reason(&g), CrashReason::UnevenGround);
    }

    #[test]
    fn chocar_con_una_pata_en_el_borde_no_manda_la_nave_al_fondo() {
        let mut g = above_pad(0.0, 0.0);
        let edge = g.terrain.points()[0];
        g.lander.x = edge.x - 5.0;
        g.lander.y = edge.y + 0.5;
        g.tick(NONE);
        assert_eq!(reason(&g), CrashReason::UnevenGround);
        assert!((g.lander.y - edge.y).abs() < 1.0, "{}", g.lander.y);
    }

    #[test]
    fn frenar_cerca_del_suelo_y_subir_no_es_aterrizar() {
        let mut g = above_pad(0.0, 4.5);
        g.lander.y = 0.5;
        g.tick(NONE);
        assert_eq!(g.state, State::Flying);
        assert_eq!(g.lander.y, 2.0);
    }

    #[test]
    fn fuera_de_rango_por_debajo() {
        // Terreno excepcional: el fondo queda a menos de -500 m.
        let mut g = Game::new(815_701);
        assert!(g.terrain.floor() < MIN_ALTITUDE);
        g.state = State::Flying;
        (g.lander.x, g.lander.y) = (900.0, -600.0);
        g.tick(NONE);
        assert_eq!(g.state, State::OutOfRange);
    }

    #[test]
    fn fuera_de_rango() {
        for (x, y) in [(1000.5, 800.0), (-1000.5, 800.0), (0.0, 5001.0)] {
            let mut g = above_pad(0.0, 0.0);
            (g.lander.x, g.lander.y) = (x, y);
            g.tick(NONE);
            assert_eq!(g.state, State::OutOfRange);
        }
        let mut g = above_pad(0.0, 1.5);
        (g.lander.x, g.lander.y) = (1000.0, 5000.0);
        g.tick(NONE);
        assert_eq!(g.state, State::Flying);
    }

    #[test]
    fn el_motivo_aparece_al_terminar_la_animacion() {
        let mut g = above_pad(0.0, -50.0);
        g.tick(NONE);
        for _ in 0..CRASH_TICKS {
            assert_eq!(g.result(), None);
            g.tick(NONE);
        }
        let (title, text) = g.result().unwrap();
        assert_eq!(title, "¡CHOQUE!");
        assert!(text.contains("vertical"));
    }

    #[test]
    fn reiniciar_conserva_el_terreno() {
        let mut g = above_pad(0.0, -50.0);
        let terrain = g.terrain.clone();
        g.tick(NONE);
        g.restart();
        assert_eq!(g.state, State::Waiting);
        assert_eq!(g.lander, Lander::default());
        assert_eq!(g.terrain, terrain);
        assert_ne!(Game::new(4).terrain, terrain);
    }

    #[test]
    fn invertir_intercambia_solo_los_laterales() {
        let normal = map_keys(true, true, false, false);
        assert!(normal.main && normal.left && !normal.right);
        let inverted = map_keys(true, true, false, true);
        assert!(inverted.main && !inverted.left && inverted.right);
    }

    /// Piloto simple: se alinea en altura y después baja sobre la plataforma.
    fn autopilot(g: &Game) -> Input {
        let l = &g.lander;
        let (a, b) = g.terrain.pad();
        let dx = (a.x + b.x) / 2.0 - l.x;
        let want_vx = (dx / 10.0).clamp(-20.0, 20.0);
        let aligned = dx.abs() < 25.0;
        let want_vy = if aligned {
            -(l.y / 12.0).clamp(4.0, 25.0)
        } else {
            ((500.0 - l.y) / 12.0).clamp(-25.0, 10.0)
        };
        Input {
            main: l.vy < want_vy,
            left: want_vx - l.vx > 0.6,
            right: want_vx - l.vx < -0.6,
        }
    }

    #[test]
    fn se_puede_ganar_en_cualquier_terreno() {
        for seed in 0..500 {
            let mut g = Game::new(seed);
            g.advance(0.0, MAIN, MAIN);
            for _ in 0..2000 {
                let input = autopilot(&g);
                g.advance(TICK, input, NONE);
            }
            assert_eq!(g.state, State::Landed, "semilla {seed}: {:?}", g.lander);
        }
    }
}
