# Lander

Port en Rust de **Lander**, el juego de George Moromisato para Windows 3.x (1990), basado en el [port en Kotlin de pilot51](https://github.com/pilot51/lander). Hay que posar la nave en terreno plano antes de quedarse sin combustible.

## Jugar

Necesitás [Rust estable](https://rustup.rs) 1.87 o posterior.

```bash
cargo run --release
```

| Tecla | Acción |
|---|---|
| Abajo | Motor principal |
| Izquierda / Derecha | Propulsor de ese lado |
| I | Invertir los laterales |
| N o F2 | Nuevo terreno |
| R o F3 | Reiniciar en el mismo terreno |

La partida arranca al apretar abajo, izquierda o derecha; la flecha arriba no se usa. Cada propulsor empuja hacia el lado contrario, como en el original: la flecha izquierda mueve la nave a la derecha. Con **I** la nave va hacia donde apunta la flecha.

Para aterrizar bien hay que tocar terreno plano a 10 m/s o menos en vertical y a 1 m/s o menos en horizontal. La nave se pierde si sube a más de 5000 m o se aleja a más de 1000 m del centro. También si baja de -500 m, algo que solo es posible en terrenos excepcionales. El tiempo corre a 10×: un segundo real son diez del juego.

## Versión web

Una sola vez, instalá el target de WebAssembly:

```bash
rustup target add wasm32-unknown-unknown
```

Compilá. El sitio completo queda en `dist/`:

```bash
./web/compilar.sh
```

Probalo en <http://localhost:8000>. Abrir `index.html` con doble clic no funciona, porque el navegador no carga WebAssembly desde `file://`.

```bash
python3 -m http.server 8000 --directory dist
```

### Publicar

`dist/` es un sitio estático con rutas relativas: sirve en cualquier hosting y también en una subcarpeta.

- **itch.io:** comprimí el contenido de `dist/` en un zip, subilo como proyecto HTML y marcá "This file will be played in the browser".
- **GitHub Pages:** publicá `dist/` en una rama `gh-pages` (Git 2.42 o posterior) y elegí esa rama en *Settings → Pages*:

  ```bash
  git worktree add --orphan -b gh-pages ../lander-pages
  cp -r dist/. ../lander-pages/
  cd ../lander-pages
  git add -A
  git commit -m "Publicar versión web"
  git push -u origin gh-pages
  ```

  Las próximas veces, desde la carpeta del proyecto:

  ```bash
  ./web/compilar.sh
  git -C ../lander-pages rm -rq .
  cp -r dist/. ../lander-pages/
  cd ../lander-pages
  git add -A
  git commit -m "Actualizar versión web"
  git push
  ```

Se juega con teclado; no hay controles táctiles.

## Desarrollo

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

- `src/lib.rs`: raíz de la biblioteca `lander`, que reúne los tres módulos siguientes.
- `src/physics.rs`: física de la nave, en metros.
- `src/terrain.rs`: terreno con semilla y contacto con el suelo.
- `src/game.rs`: estados de la partida y reloj de paso fijo.
- `src/main.rs`: ventana, teclado, dibujo y HUD.
- `docs/spec.md`: reglas del original y diferencias de este port.

El código de la biblioteca no usa gráficos, aunque macroquad es dependencia del paquete y se compila igual.

## Licencia

[Apache 2.0](LICENSE), igual que el port de pilot51. Los créditos están en [NOTICE](NOTICE). Los gráficos son propios.
