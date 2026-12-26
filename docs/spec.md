# Especificación de Lander

Describe el comportamiento del port en Kotlin de pilot51, commit `05fa740` (28/01/2023), y en qué se diferencia el port en Rust.

Archivos citados:

- **VM**: `reference/common/src/commonMain/kotlin/com/pilot51/lander/LanderViewModel.kt`
- **GU**: `GroundUtils.kt`, en la misma carpeta
- **JV**: `reference/java-app/src/main/kotlin/com/pilot51/lander/LanderView.kt` (escritorio)
- **MSG**: `reference/java-app/src/main/resources/messages.properties`

`Ground.kt` y `Platform.kt` (common) solo declaran `expect`: el contenedor del terreno y la interfaz de dibujo, texto y diálogos. No tienen reglas del juego.

## 1. Valores supuestos y valores reales

El port partió de una lista de valores tomada de una lectura rápida del código. Esta tabla recoge los que resultaron distintos.

| Tema | Supuesto | Código | Dónde |
|---|---|---|---|
| Relación de tiempo | `dt` recalibrado al arrancar | La calibración nunca se ejecuta. `dt` es siempre 0,5 s | VM `updateLander` |
| Plataforma | 4 puntos | 4 **tramos**: 5 puntos a la misma altura | VM `createGround` |
| Altura máxima | 1/6 de la pantalla (83 px) | Es un límite blando que se puede superar | VM `createGround` |
| Aterrizaje | Sobre la plataforma | Sobre cualquier terreno plano; no comprueba que sea la plataforma | VM `landedFlat` |
| Límite horizontal | ~1000 m | Exactamente 1000 m, con `>` estricto | VM `updateLander` |
| Límite inferior | < -500 m | Casi nunca se alcanza: antes hay contacto con el fondo de la pantalla, salvo en terrenos excepcionales con la plataforma a 139 px o más | VM `updateLander`, `contactGround` |
| Variación por paso | ±25 px | De -25 a +25 px. El número al azar va de -25 a +24 | VM `createGround` |
| Inicio de partida | Primera tecla | Al **soltar** una tecla de propulsor, o al apretar un botón en pantalla | VM `keyReleased`, `buttonPressed` |

Coinciden con el código: masas, combustible, fuerzas, consumos, gravedad, velocidades máximas de aterrizaje, techo de 5000 m y 31 puntos de terreno.

## 2. Física

### Constantes (VM, propiedades de la clase y `companion object`)

| Magnitud | Valor |
|---|---|
| Masa sin combustible | 1000 kg |
| Combustible inicial | 1000 kg |
| Motor principal | 10 000 N, 10 kg/s |
| Cada propulsor lateral | 2000 N, 2 kg/s |
| Gravedad | 3 m/s² |
| Altitud inicial | 1000 m, en reposo y centrado |

### Un paso (VM `landerMotion`)

1. `masa = 1000 + combustible`, con el combustible **anterior** al consumo del paso.
2. `ax = 0`, `ay = -3`.
3. Si `combustible > 0`:
   - principal: `ay += 10000 / masa`
   - izquierdo: `ax += 2000 / masa` (empuja hacia la **derecha**)
   - derecho: `ax -= 2000 / masa` (empuja hacia la **izquierda**)
   - se resta la suma de consumos × `dt`, sin bajar de 0. El último paso con combustible empuja completo aunque no alcance para todo el paso.
4. Euler semiimplícito: primero `v += a·dt`, después `pos += v·dt` con la velocidad nueva.

No hay rozamiento. Con el tanque lleno el motor da 5 m/s² (2 netos); casi vacío, 10 m/s² (7 netos).

### Tiempo simulado y tiempo real

- `updateLander` corre como máximo una vez cada `UPDATE_TIME = 50` ms (JV `paintComponent`), y cada llamada avanza `dt = 0.5` s. La relación nominal es **10 segundos simulados por segundo real**.
- La calibración sería `dt = 7.5 × tiempo medio por tick`, o sea 7,5×. Es código muerto: `LND_NEW` asigna `LND_TIMING` y, en la misma llamada, lo pisa con `LND_HOLD`. Además `nTimerLoop`, `dwTickCount` y `bTimed` son variables locales que se reinician en cada llamada. Ese 7,5× es probablemente la intención del juego de 1990, pero no se puede confirmar con este repo.
- El bucle mira el reloj una vez por cuadro. Con el tope de 120 FPS (`Utils.capFrameRate`, espera de 8 ms) el tick cae cada ~56 ms, y la relación efectiva calculada es ~9×. Es una estimación, no una medición.
- Referencias a 10×: caída libre desde 1000 m = 52 ticks = 2,6 s reales, impacto a 78 m/s. Motor principal continuo: 200 ticks = 10 s reales de combustible.

## 3. Coordenadas y escala

Lienzo de 800 × 500 px (VM `xClient`, `yClient`). La nave mide 32 × 30 px y su posición es el **centro de la base** (VM `drawLander`).

- Vertical: `yScale = 1200 / (500 - alturaPlataforma - 30)` m/px, según la altura de la plataforma (VM `createGround`): 2,58 con la mínima (5 px) y 3,10 con la máxima nominal (83 px). Los terrenos que empiezan por encima de 83 px pueden superarla: en esos mismos 200 000 terrenos de la sección 4 llegó a 105 px (3,29). 1200 m de altitud equivalen a la nave tocando el borde superior.
- Horizontal: `yScale / 2` m/px (VM `landerMotion`). El dibujo es **anisótropo**: un metro horizontal ocupa el doble de píxeles que uno vertical.
- Altitud = `(landerY - yGroundZero) × yScale`; cero es la plataforma (VM `drawStatus`).
- La nave puede salir de la vista sin perder: el borde lateral está a 516–620 m del centro con alturas nominales (658 m en el caso de 105 px) y el límite a 1000 m; el techo visible está a 1200 m y el límite a 5000 m.

## 4. Terreno (VM `createGround`)

Alturas en px desde el borde inferior.

- 31 puntos. `x(i) = i·26 + i·20/30` (división entera), de 0 a 800.
- Altura inicial: 5 + azar en 0..82.
- Inicio de la plataforma: azar uniforme en los puntos 1 a 27 (contando desde 1). Desde ahí, 4 tramos planos (~106 px, ~150 m).
- En los demás pasos, `d` = azar entero en -25..24, donde `d` positivo **baja** el terreno. Si la altura nueva queda estrictamente entre 5 y 83, se acepta; si no, se aplica `-d`.
- El rebote no vuelve a comprobar los límites, pero no alcanza para superar 83 px por sí solo. Eso pasa solo si la altura inicial ya es de 84 a 87 px, o sea en 4 de cada 83 terrenos (4,8 %); desde ahí puede seguir subiendo. En 200 000 terrenos del port en Rust (semillas 0 a 199 999) el máximo fue 161 px.
- Ningún terreno baja de 5 px.
- El relleno se cierra por las esquinas inferiores y se dibuja en blanco sobre negro.

"Nuevo" borra `GroundUtils.currentGround` y genera otro terreno (VM `gameNew`); "Reiniciar" solo repone la nave y conserva el terreno (VM `gameRestart`, `LND_RESTART`). GU guarda las alturas como texto separado por espacios.

## 5. Contacto y resultado

### Contacto (VM `contactGround`)

Se evalúa después de cada paso, sobre el ancho de la nave (±16 px). Hay contacto si se cumple cualquiera:

- un vértice del terreno bajo la nave está a la altura de la base o más arriba, con 1 px de tolerancia;
- el terreno interpolado en el borde izquierdo o derecho alcanza la base;
- la base llega al fondo del lienzo (`landerY <= 0`).

Además, `contactGround` guarda en `contactPoints` los vértices bajo la nave y el terreno en ambos bordes, redondeados a píxel, haya contacto o no. El fondo del lienzo no agrega puntos.

### Aterrizaje correcto (VM `updateLander`, `LND_ENDGAME`; `landedFlat`)

Todos los puntos de contacto a la misma altura, `|vy| <= 10` y `|vx| <= 1`. Los límites están incluidos.

### Motivo del choque, por prioridad (VM `updateLander`, `LND_EXPLODE`)

1. `|vy| > 10`: velocidad vertical.
2. `|vx| > 1`: velocidad horizontal.
3. Ángulo: solo en modo rotación, fuera de alcance.
4. Resto: terreno no plano.

### Fuera de rango (VM `updateLander`, `LND_ACTIVE`)

Altitud > 5000 m, altitud < -500 m o `|x - centro| > 1000 m`. El contacto se comprueba antes y tiene prioridad.

El límite de -500 m exige que el fondo del lienzo quede más abajo, o sea una plataforma a 139 px o más: 30 de 20 millones de terrenos simulados. Se alcanza sobre todo fuera de los bordes del mapa. Dentro, hace falta además un valle muy por debajo de la plataforma: 35 de 160 millones de terrenos, por ejemplo la semilla 1047973 del port en Rust (plataforma a 234 px y mínimo de 87).

## 6. Estados

Los 13 estados de VM (`companion object`) se reducen a:

| Rust | Kotlin |
|---|---|
| Esperando | `LND_NEW`, `LND_TIMING`, `LND_RESTART`, `LND_HOLD` |
| Volando | `LND_ACTIVE` |
| Aterrizado | `LND_SAFE` → `LND_INACTIVE` |
| Estrellado (con animación) | `LND_CRASH1..3`, `LND_EXPLODE` → `LND_INACTIVE` |
| Fuera de rango | `LND_OUTOFRANGE` → `LND_INACTIVE` |

`LND_ENDGAME` es el tick que decide entre aterrizado y estrellado.

**Animación del choque**: la nave baja hasta el terreno bajo su centro; 3 cuadros de rotura de 1 tick; 10 de explosión de 2 ticks; 12 ticks alternando los dos últimos. El mensaje aparece en el tick siguiente. Con el tick que decide el resultado (`LND_ENDGAME`), son 37 desde el contacto: 1,85 s.

## 7. Controles (JV `init`, VM `keyPressed`, `setFiringLeft`, `setFiringRight`)

| Tecla | Acción |
|---|---|
| Abajo | Motor principal |
| Izquierda | Propulsor izquierdo: la nave va a la **derecha** |
| Derecha | Propulsor derecho: la nave va a la **izquierda** |
| F2 / F3 | Nuevo / Reiniciar |

`bReverseSideThrust` intercambia los laterales; por defecto está apagado. También hay tres botones para mouse.

## 8. HUD y dibujo

- Arriba a la derecha: altitud, velocidad X, velocidad Y y combustible, con 2 decimales (VM `drawStatus`; etiquetas en JV `paintComponent`). Se refresca cada 6 ticks (300 ms) y siempre al terminar.
- Velocidad Y positiva es hacia arriba; velocidad X positiva, hacia la derecha.
- Orden: fondo negro, terreno blanco, etiquetas, nave (JV `paintComponent`).
- Las llamas parpadean cada ~50 ms y solo se ven volando y con combustible (VM `drawLander`). La principal va bajo la nave; las laterales, a 29 px del centro.
- Mensajes finales en MSG. El choque vertical elige uno de tres al azar (VM `endGameDialog`).

## 9. Defectos del original

1. **Altitud de la primera partida.** JV `init` llama a `createGround` antes de `LND_NEW`, que entonces reutiliza ese terreno por la rama de mapas cargados, con `yGroundZero = 0`. En esa partida la altitud se mide desde el fondo de la pantalla y no desde la plataforma.
2. **Aterrizaje fuera del mapa.** Más allá de los bordes no hay puntos de contacto, y `landedFlat` da verdadero con la lista vacía. Tocar el fondo despacio cuenta como aterrizaje correcto.
3. **Terreno más alto que el máximo**, descrito en la sección 4.

## 10. Decisiones del port en Rust

| Tema | Decisión |
|---|---|
| Tiempo | Paso fijo `dt = 0.5` s cada 50 ms reales (10×), con acumulador. El render interpola entre los dos últimos pasos |
| Unidades | Metros, con origen en el centro horizontal y en la plataforma. El terreno se genera en la grilla de 800 × 500 y se convierte a metros una sola vez |
| Generación del terreno | Mismo algoritmo, incluido el límite blando de altura. Se agrega un tope de 400 px, porque a 470 px la escala se divide por cero; en la práctica ningún terreno llega |
| Aterrizaje | Cualquier terreno plano, como el código |
| Defecto 1 | Se corrige: la altitud siempre se mide desde la plataforma |
| Defecto 2 | Se corrige: fuera del mapa es choque por terreno no plano |
| Inicio | Al **apretar** la primera tecla de propulsor, que ya actúa. En el original arranca al soltarla |
| Laterales | Sentido original por defecto, con opción de invertir |
| Nuevo / Reiniciar | F2 / F3 y también N / R, porque los navegadores usan F3 para buscar |
| Contacto al subir | La tolerancia de 1 px no vale si la nave sube: tiene que tocar el suelo. En el original, frenar a menos de 1 px de la plataforma y empezar a subir cuenta como aterrizaje |
| Choque en el borde | Con el centro fuera del mapa, la nave queda donde chocó, sin pasar del extremo del terreno |
| Nave en el suelo | Al tocar, se apoya en la superficie. En el original el último paso puede dejarla unos metros por debajo |
| HUD | Se refresca en cada paso (50 ms) y no cada 300 ms: a 10× el dato viejo confunde |
| Toques cortos | Una tecla apretada y soltada entre dos pasos enciende el motor durante un paso; el original la ignora |
| Llamas | Siguen al motor: la de un toque corto se ve hasta que termina el paso que encendió, y también se ve en el paso que vacía el tanque. El original solo la dibuja si queda combustible. Alterna entre larga y corta cada 50 ms, en vez de prenderse y apagarse |
| Duración del choque | 35 pasos desde el contacto hasta el mensaje (1,75 s), 100 ms menos que el original, que usa un tick para decidir el resultado y otro para mostrar el mensaje |
| Gráficos | Primitivas propias; no se usa ningún PNG del repo |
