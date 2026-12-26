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
// LanderView.kt y LanderViewModel.kt (https://github.com/pilot51/lander).

//! Ventana, teclado y dibujo. Acá se convierten los metros a píxeles.

use lander::game::{BLAST_TICKS, BREAK_TICKS, CRASH_TICKS, Game, State, map_keys, next_seed};
use lander::physics::{Input, Lander};
use lander::terrain::{GRID_HEIGHT, GRID_WIDTH, Terrain};
use macroquad::prelude::*;

const WIDTH: f32 = GRID_WIDTH as f32;
const HEIGHT: f32 = GRID_HEIGHT as f32;
const FONT: f32 = 16.0;
/// Escala mínima. Con menos, la letra se trunca a 0 px; con escala 0, además,
/// el ancho del texto sería 0/0.
const MIN_SCALE: f32 = 1.0 / FONT;
/// Segundos entre la llama larga y la corta. El original usa el mismo ritmo, pero
/// la prende y la apaga.
const FLICKER: f64 = 0.05;

/// Contornos de la nave, convexos, con el origen en el centro de la base e y
/// hacia arriba. Ocupan los 32 × 30 px que usa el contacto con el suelo.
const HULL: [&[(f32, f32)]; 5] = [
    // Tobera
    &[(-3.0, 8.0), (3.0, 8.0), (5.0, 3.0), (-5.0, 3.0)],
    // Patas
    &[(-9.0, 13.0), (-6.0, 8.0), (-13.0, 0.0), (-16.0, 0.0)],
    &[(9.0, 13.0), (6.0, 8.0), (13.0, 0.0), (16.0, 0.0)],
    // Etapa de descenso
    &[(-11.0, 15.0), (11.0, 15.0), (9.0, 8.0), (-9.0, 8.0)],
    // Cabina
    &[
        (-5.0, 30.0),
        (5.0, 30.0),
        (10.0, 25.0),
        (10.0, 19.0),
        (6.0, 15.0),
        (-6.0, 15.0),
        (-10.0, 19.0),
        (-10.0, 25.0),
    ],
];
const WINDOW: &[(f32, f32)] = &[(-5.0, 26.0), (5.0, 26.0), (3.0, 21.0), (-3.0, 21.0)];

/// Lienzo de 800 × 500 centrado y escalado a la ventana.
struct Canvas {
    scale: f32,
    origin: Vec2,
}

impl Canvas {
    fn fit() -> Self {
        let scale = (screen_width() / WIDTH)
            .min(screen_height() / HEIGHT)
            .max(MIN_SCALE);
        Self {
            scale,
            origin: vec2(
                (screen_width() - WIDTH * scale) / 2.0,
                (screen_height() - HEIGHT * scale) / 2.0,
            ),
        }
    }

    fn at(&self, p: Vec2) -> Vec2 {
        self.origin + p * self.scale
    }

    fn line(&self, a: Vec2, b: Vec2, width: f32, color: Color) {
        let (a, b) = (self.at(a), self.at(b));
        draw_line(a.x, a.y, b.x, b.y, width * self.scale, color);
    }

    fn rect(&self, pos: Vec2, size: Vec2, color: Color) {
        let p = self.at(pos);
        draw_rectangle(p.x, p.y, size.x * self.scale, size.y * self.scale, color);
    }

    /// Polígono convexo relleno, con borde.
    fn polygon(&self, points: &[Vec2], fill: Color, border: Color) {
        for w in points[1..].windows(2) {
            draw_triangle(self.at(points[0]), self.at(w[0]), self.at(w[1]), fill);
        }
        for (i, &p) in points.iter().enumerate() {
            self.line(p, points[(i + 1) % points.len()], 1.5, border);
        }
    }

    fn text(&self, text: &str, pos: Vec2, size: f32) {
        let p = self.at(pos);
        draw_text(text, p.x, p.y, size * self.scale, WHITE);
    }

    fn text_width(&self, text: &str, size: f32) -> f32 {
        measure_text(text, None, (size * self.scale) as u16, 1.0).width / self.scale
    }

    /// Tapa lo que se haya dibujado fuera del lienzo.
    fn mask_outside(&self) {
        // Con la escala mínima el lienzo puede exceder la ventana: no hay franjas.
        let (w, h, o) = (screen_width(), screen_height(), self.origin.max(Vec2::ZERO));
        draw_rectangle(0.0, 0.0, w, o.y, BLACK);
        draw_rectangle(0.0, h - o.y, w, o.y, BLACK);
        draw_rectangle(0.0, 0.0, o.x, h, BLACK);
        draw_rectangle(w - o.x, 0.0, o.x, h, BLACK);
    }
}

/// Metros a píxeles del lienzo.
fn to_canvas(terrain: &Terrain, x: f32, y: f32) -> Vec2 {
    let (sx, sy) = terrain.scale();
    vec2(WIDTH / 2.0 + x / sx, HEIGHT - (y - terrain.floor()) / sy)
}

/// Punto local de la nave (y hacia arriba) a píxeles del lienzo.
fn local(base: Vec2, (x, y): (f32, f32)) -> Vec2 {
    base + vec2(x, -y)
}

fn draw_terrain(c: &Canvas, terrain: &Terrain) {
    for w in terrain.points().windows(2) {
        let a = to_canvas(terrain, w[0].x, w[0].y);
        let b = to_canvas(terrain, w[1].x, w[1].y);
        let (a0, b0) = (vec2(a.x, HEIGHT), vec2(b.x, HEIGHT));
        draw_triangle(c.at(a), c.at(b), c.at(b0), WHITE);
        draw_triangle(c.at(a), c.at(b0), c.at(a0), WHITE);
    }
}

/// Dibuja el casco. `spread` separa las piezas al romperse, en píxeles.
fn draw_hull(c: &Canvas, base: Vec2, spread: f32) {
    let directions = [
        (0.0, -0.3),
        (-1.0, 0.0),
        (1.0, 0.0),
        (0.3, 0.2),
        (-0.4, 1.0),
    ];
    for (part, (dx, dy)) in HULL.iter().zip(directions) {
        let offset = vec2(dx, -dy) * spread;
        let points: Vec<Vec2> = part.iter().map(|&p| local(base, p) + offset).collect();
        c.polygon(&points, BLACK, WHITE);
    }
    if spread == 0.0 {
        let points: Vec<Vec2> = WINDOW.iter().map(|&p| local(base, p)).collect();
        c.polygon(&points, WHITE, WHITE);
    }
}

fn draw_flames(c: &Canvas, base: Vec2, firing: Input) {
    let long = (get_time() / FLICKER) as i64 % 2 == 0;
    let flame = |points: [(f32, f32); 3]| {
        c.polygon(&points.map(|p| local(base, p)), WHITE, BLACK);
    };
    if firing.main {
        let tip = if long { -22.0 } else { -11.0 };
        flame([(-5.0, 2.0), (5.0, 2.0), (0.0, tip)]);
    }
    let tip = if long { 27.0 } else { 19.0 };
    if firing.left {
        flame([(-11.0, 25.0), (-11.0, 19.0), (-tip, 22.0)]);
    }
    if firing.right {
        flame([(11.0, 25.0), (11.0, 19.0), (tip, 22.0)]);
    }
}

/// Animación de choque: rotura, explosión, fuego y restos.
fn draw_crash(c: &Canvas, base: Vec2, ticks: u32) {
    if ticks < BREAK_TICKS {
        draw_hull(c, base, 2.0 + 3.0 * ticks as f32);
        return;
    }
    let ticks = ticks - BREAK_TICKS;
    if ticks < BLAST_TICKS {
        let t = ticks as f32 / BLAST_TICKS as f32;
        // Esquirlas en abanico, siempre por encima del suelo.
        for i in 0..15 {
            let angle = std::f32::consts::PI * (i as f32 + 0.5) / 15.0;
            let speed = 45.0 + 25.0 * ((i * 7) % 5) as f32 / 4.0;
            let dir = vec2(angle.cos(), -angle.sin());
            let far = base + dir * speed * (t + 0.15);
            c.line(far - dir * 9.0 * (1.0 - t), far, 2.0, WHITE);
        }
        // Bola de fuego con borde dentado que crece y se vacía.
        let radius = 8.0 + 24.0 * t;
        let rim: Vec<Vec2> = (0..=16)
            .map(|i| {
                let angle = std::f32::consts::PI * i as f32 / 16.0;
                let r = radius
                    * if (i + ticks / 2).is_multiple_of(2) {
                        1.0
                    } else {
                        0.72
                    };
                base + vec2(angle.cos(), -angle.sin()) * r
            })
            .collect();
        for w in rim.windows(2) {
            if t < 0.5 {
                draw_triangle(c.at(base), c.at(w[0]), c.at(w[1]), WHITE);
            }
            c.line(w[0], w[1], 1.5, WHITE);
        }
        return;
    }
    // Restos: chapas y una pata torcida.
    for part in [
        [(-15.0, 0.0), (-9.0, 7.0), (-2.0, 0.0)],
        [(-4.0, 0.0), (3.0, 10.0), (9.0, 0.0)],
        [(7.0, 0.0), (15.0, 4.0), (16.0, 0.0)],
    ] {
        c.polygon(&part.map(|p| local(base, p)), BLACK, WHITE);
    }
    if ticks < CRASH_TICKS - BREAK_TICKS {
        let lean = if ticks.is_multiple_of(2) { 3.0 } else { -3.0 };
        for (x, h) in [(-8.0, 14.0), (2.0, 22.0), (10.0, 12.0)] {
            let points = [(x - 3.0, 6.0), (x + 3.0, 6.0), (x + lean, h)];
            c.polygon(&points.map(|p| local(base, p)), WHITE, BLACK);
        }
    }
}

fn number(value: f32) -> String {
    // Evita mostrar "-0,00".
    let value = if value.abs() <= 0.005 { 0.0 } else { value };
    format!("{value:.2}").replace('.', ",")
}

fn draw_hud(c: &Canvas, lander: &Lander, inverted: bool) {
    let rows = [
        ("Altitud", lander.y, "m"),
        ("Velocidad X", lander.vx, "m/s"),
        ("Velocidad Y", lander.vy, "m/s"),
        ("Combustible", lander.fuel, "kg"),
    ];
    for (i, (label, value, unit)) in rows.into_iter().enumerate() {
        let y = 30.0 + 20.0 * i as f32;
        let value = number(value);
        c.text(label, vec2(WIDTH - 200.0, y), FONT);
        let x = WIDTH - 45.0 - c.text_width(&value, FONT);
        c.text(&value, vec2(x, y), FONT);
        c.text(unit, vec2(WIDTH - 38.0, y), FONT);
    }
    let sides = if inverted { "invertidos" } else { "normales" };
    let help = [
        "Abajo: motor principal",
        "Izquierda / Derecha: laterales",
        &format!("I: laterales {sides}"),
        "N o F2: nuevo terreno",
        "R o F3: reiniciar",
    ];
    for (i, line) in help.into_iter().enumerate() {
        c.text(line, vec2(16.0, 30.0 + 20.0 * i as f32), FONT);
    }
}

/// Parte `text` en renglones de hasta `width` píxeles del lienzo.
fn wrap(c: &Canvas, text: &str, width: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let last = lines.last_mut().expect("siempre hay un renglón");
        let candidate = if last.is_empty() {
            word.to_string()
        } else {
            format!("{last} {word}")
        };
        if last.is_empty() || c.text_width(&candidate, FONT) <= width {
            *last = candidate;
        } else {
            lines.push(word.to_string());
        }
    }
    lines
}

fn draw_dialog(c: &Canvas, title: &str, message: &str, footer: &str) {
    let width = 380.0;
    let lines = wrap(c, message, width - 40.0);
    let height = 90.0 + 20.0 * lines.len() as f32;
    let pos = vec2((WIDTH - width) / 2.0, 150.0);
    c.rect(pos, vec2(width, height), WHITE);
    c.rect(pos + 2.0, vec2(width - 4.0, height - 4.0), BLACK);
    let centred = |text: &str, y: f32, size: f32| {
        let x = (WIDTH - c.text_width(text, size)) / 2.0;
        c.text(text, vec2(x, pos.y + y), size);
    };
    centred(title, 32.0, 24.0);
    for (i, line) in lines.iter().enumerate() {
        centred(line, 60.0 + 20.0 * i as f32, FONT);
    }
    centred(footer, height - 14.0, FONT);
}

fn draw(game: &Game, inverted: bool) {
    clear_background(BLACK);
    let c = Canvas::fit();
    draw_terrain(&c, &game.terrain);
    let view = game.view();
    let base = to_canvas(&game.terrain, view.x, view.y);
    match game.state {
        State::Crashed { ticks, .. } => draw_crash(&c, base, ticks),
        State::Flying => {
            draw_flames(&c, base, game.firing());
            draw_hull(&c, base, 0.0);
        }
        State::Waiting | State::Landed | State::OutOfRange => draw_hull(&c, base, 0.0),
    }
    c.mask_outside();
    draw_hud(&c, &game.lander, inverted);
    if game.state == State::Waiting {
        let text = "Presioná abajo, izquierda o derecha para empezar";
        let x = (WIDTH - c.text_width(text, 20.0)) / 2.0;
        c.text(text, vec2(x, 220.0), 20.0);
    }
    if let Some((title, message)) = game.result() {
        draw_dialog(
            &c,
            title,
            message,
            "N o F2: nuevo terreno    R o F3: reiniciar",
        );
    }
}

/// Semilla tomada del reloj, en milisegundos.
fn clock_seed() -> u64 {
    (macroquad::miniquad::date::now() * 1000.0) as u64
}

fn window_conf() -> Conf {
    Conf {
        window_title: "Lander".to_owned(),
        window_width: GRID_WIDTH,
        window_height: GRID_HEIGHT,
        high_dpi: true,
        sample_count: 4,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut seed = clock_seed();
    let mut game = Game::new(seed);
    let mut inverted = false;
    loop {
        if is_key_pressed(KeyCode::N) || is_key_pressed(KeyCode::F2) {
            seed = next_seed(seed, clock_seed());
            game = Game::new(seed);
        } else if is_key_pressed(KeyCode::R) || is_key_pressed(KeyCode::F3) {
            game.restart();
        }
        if is_key_pressed(KeyCode::I) {
            inverted = !inverted;
        }
        let keys = |check: fn(KeyCode) -> bool| {
            map_keys(
                check(KeyCode::Down),
                check(KeyCode::Left),
                check(KeyCode::Right),
                inverted,
            )
        };
        let held = keys(is_key_down);
        game.advance(get_frame_time(), held, keys(is_key_pressed));
        draw(&game, inverted);
        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn el_cero_no_lleva_signo() {
        for value in [0.0, -0.0, 0.005, -0.005, -0.004] {
            assert_eq!(number(value), "0,00");
        }
        assert_eq!(number(-0.0051), "-0,01");
        assert_eq!(number(-12.5), "-12,50");
    }
}
