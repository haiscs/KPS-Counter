# KPS Counter — guía de usuario

[English](USER_GUIDE.md) · **Español**

Contador de **pulsaciones por segundo (KPS)** para Windows 10/11 x64, pensado para osu!,
osu!mania, Geometry Dash y juegos de ritmo. Un único `KPS-Counter.exe` portátil de ~1,3 MB, sin
instalación ni dependencias.

Esta guía explica cómo usarlo. Para el funcionamiento interno, consulta
[ARCHITECTURE.md](ARCHITECTURE.md) (diseño), [PERFORMANCE.md](PERFORMANCE.md) (mediciones) y
[TESTING.md](TESTING.md) (pruebas). Los cambios de cada versión están en
[CHANGELOG.md](../CHANGELOG.md).

## Contenido

- [Funciones](#funciones)
- [Uso](#uso) · [Menú](#menú) · [Configuración](#configuración) · [Ratón](#ratón) · [Organizar entradas](#organizar-entradas-arrastrar-y-soltar)
  · [Pestañas](#pestañas) · [Varias instancias](#varias-instancias) · [Ventana](#ventana)
  · [Opciones](#opciones) · [Idioma](#idioma) · [Línea de órdenes](#línea-de-órdenes)
- [Perfiles y memoria](#perfiles-y-memoria)
- [Privacidad y seguridad](#privacidad-y-seguridad) · [Limitaciones conocidas](#limitaciones-conocidas)

## Funciones

- KPS total y por entrada con **ventana deslizante exacta de 1 s**, pulsaciones totales y
  récords; cifra con 1, 2 o 3 decimales opcional, recalculada a 1000 Hz.
- Captura global con **Raw Input** (funciona con el juego en primer plano), sin hooks ni
  inyección. Ignora la auto-repetición de Windows y recupera teclas «atascadas» tras perder el foco.
- **Teclado y ratón**: cualquier tecla, botones MB1–MB5 y la rueda en sus cuatro sentidos.
- **Perfiles JSON** con sus preferencias y su **memoria histórica** propia (pulsaciones por
  entrada, récord con fecha, sesiones, tiempo de uso), con escritura atómica y recuperación.
- **Cuadrícula con posiciones fijas**: arrastrar y soltar, huecos respetados, filas o columnas.
- **Pestañas** con estadísticas propias y **varias instancias** a la vez, cada una con su perfil.
- Overlay: siempre visible, sin bordes, fondo transparente, opacidad, click-through, modo
  compacto, colores, tamaño ajustable y atajo global para ocultar/mostrar (`Ctrl+Shift+K`).
- Inicio con Windows en modo oculto, autoguardado configurable e interfaz en inglés o español.
- Portátil: todo se guarda en `presets\` junto al `.exe`.

## Uso

1. Ejecuta `KPS-Counter.exe` (no requiere instalación ni permisos de administrador).
2. Elige cómo empezar en el **selector de perfiles** (aparece en cada inicio):
   - **A · New Config**: crea un perfil nuevo con el nombre que escribas (teclas Z y X,
     estadísticas a cero).
   - **B · Latest Config**: abre el último perfil utilizado, con sus preferencias y toda su memoria.
   - **C · Custom Config**: todos los perfiles de la carpeta, con buscador (coincidencia parcial,
     sin distinguir mayúsculas) y, para cada uno, pulsaciones históricas, récord de KPS, número de
     entradas y fecha de último uso. Doble clic o *Abrir seleccionado* para abrirlo. La lista
     detecta sola los archivos nuevos o modificados.
3. **Clic derecho** en la ventana o en el icono «K» de la bandeja abre el [menú](#menú).
4. Arrastra la ventana desde cualquier punto (en modo *Organizar*, desde fuera de las entradas).
   Sin bordes, se redimensiona desde los márgenes.
5. Con *Ignorar clics del ratón* activo la ventana no recibe el ratón: usa el icono de la bandeja
   para desactivarlo. En modo *Organizar* se desactiva temporalmente.

### Menú

| Elemento | Contenido |
|---|---|
| **Perfil: …** · *Cambiar de perfil…* · *Abrir otra instancia* | Guarda el perfil actual y vuelve al selector; abre otra instancia con su propio selector. |
| *Ocultar* / *Mostrar* | Igual que el atajo global. |
| **Entradas** | *Añadir tecla…* (pulsa la tecla; Esc cancela), *Añadir botón del ratón* (MB1–MB5), *Añadir rueda del ratón* (arriba, abajo, izquierda, derecha); para cada entrada (`KEY: Z`, `MOUSE: MB4`…): *Cambiar tecla…*, *Mover a pestaña*, *Quitar*; *Restablecer entradas (Z, X)*. |
| **Pestañas** | *Nueva pestaña…*, abrir, *Cambiar nombre…*, *Mover a la izquierda / derecha*, *Eliminar…*. |
| **Disposición** | *Organizar arrastrando*, *Filas* / *Columnas*, *Todo en una línea*, *Una por línea*. |
| **Estadísticas** | Resumen de la memoria histórica; *Reiniciar sesión* (conserva el histórico); *Borrar memoria histórica…* (con confirmación y copia de seguridad). |
| *Abrir configuración…* | Abre la ventana de [Configuración](#configuración). |
| *Salir* | Guarda y cierra. |

### Configuración

*Menú › Abrir configuración…* abre una ventana con todas las preferencias. Los cambios se aplican al
momento.

| Página | Contenido |
|---|---|
| **Este perfil** (se guarda en el perfil) | Ventana: compacto, sin bordes, siempre visible, fondo transparente, ignorar clics del ratón, opacidad. Estadísticas: independientes por pestaña o compartidas; récord y total (predeterminado) o solo esta sesión; decimales (1, 2 o 3) con las frecuencias medidas. Autoguardado (solo al cerrar y al cambiar / con un intervalo fijo / después de cada pulsación) y su intervalo. Atajo ocultar/mostrar (*Cambiar…* y pulsa el atajo nuevo). *Restablecer las preferencias del perfil…* (conserva las estadísticas). |
| **Colores** (se guarda en el perfil) | Fondo, texto y acento, cada uno en RGB (0–255) y en HEX (`#RRGGBB` o `#RGB`); al escribir en uno se actualizan el otro y la ventana. *Por defecto* restablece cada color. |
| **General** (`settings.json`, para todos los perfiles) | *Idioma / Language*, *Iniciar con Windows (oculto)*, *Ocultar siempre*, botones Minimizar y Cerrar (ver [Ventana](#ventana) y [Opciones](#opciones)) y actualizaciones. |

### Ratón

- **Botones**: MB1 (izquierdo), MB2 (derecho), MB3 (central / rueda pulsada), MB4 y MB5
  (laterales). Se identifican por el botón físico (no cambian si intercambias los botones en
  Windows). Pulsar y soltar cuenta una vez; mantenerlo no cuenta más; varios a la vez cuentan
  por separado.
- **Rueda**: SCROLL UP / DOWN / LEFT / RIGHT son eventos discretos. Cuenta **una entrada por
  muesca** (120 unidades de `WHEEL_DELTA`): una rueda de alta resolución que envía 8 eventos de
  15 unidades por muesca cuenta 1, no 8; un evento con dos muescas cuenta 2. MB3 y los movimientos
  de la rueda son entradas distintas.
- Las celdas del ratón llevan un icono de ratón; en menús y en el JSON se identifican como
  `MOUSE: …` frente a `KEY: …`.
- Con teclado y ratón a la vez, la barra de estado desglosa la actividad: «Teclado: N KPS ·
  Ratón: M CPS» (pulsaciones y clics por segundo). La cabecera (KPS, récord, total) es la
  **actividad combinada** de todas las entradas; *Estadísticas* muestra también el histórico por
  dispositivo.
- **Los clics y la rueda sobre las ventanas de KPS Counter no se cuentan** (son interacción con
  el contador, p. ej. al organizar las entradas). Con *Ignorar clics del ratón* activo los clics
  atraviesan la ventana y sí cuentan.
- El ratón solo se registra en Raw Input mientras el perfil monitoriza alguna entrada del ratón
  (ver [PERFORMANCE.md](PERFORMANCE.md)).

### Organizar entradas (arrastrar y soltar)

Menú › *Disposición* › *Organizar arrastrando*. Las entradas muestran un contorno punteado y la
barra de estado indica «Organizando: arrastra las entradas o pestañas · Esc: terminar».

- **Cuadrícula con posiciones fijas**: cada entrada guarda su fila y su **columna**. Los huecos se
  respetan y nada se compacta hacia la izquierda: Num 1 puede quedar en la columna 5 aunque la 4
  esté vacía. El ancho de la cuadrícula es la última columna usada.
- **Arrastra** una entrada (a partir de unos píxeles de movimiento; un clic no mueve nada). Su
  celda queda vacía, una copia sigue al cursor y un **contorno** marca la celda de destino:
  - celda **vacía** → la entrada se coloca ahí;
  - celda **ocupada** → las dos entradas se **intercambian**;
  - justo a la **derecha de la última columna** (una barra vertical) → una columna nueva;
  - cerca del borde superior o inferior de una fila (izquierdo o derecho de una columna), una
    barra de lado a lado → **línea nueva**, en la misma columna;
  - sobre la cabecera de otra pestaña → la entrada se mueve a esa pestaña.

  Ninguna otra entrada cambia de sitio.
- **Suelta** para aplicar el cambio. Solo entonces se modifica la distribución, y se guarda una
  sola vez. Soltar fuera de la zona de entradas, pulsar **Esc**, hacer **clic derecho**, ocultar
  la ventana o pasar el foco a otra ventana **cancela** el arrastre sin cambiar nada.
- Las líneas que quedan vacías desaparecen. No hay límite de líneas; la cuadrícula se adapta al
  tamaño de la ventana. Si una distribución deja las celdas por debajo de un tamaño legible, la
  ventana crece lo justo al soltar (sin salir de la pantalla).
- **Clic derecho** sobre una entrada: *Empezar una línea nueva aquí* (conserva su columna),
  *Cambiar tecla…*, *Mover a pestaña*, *Quitar* (su celda queda vacía), *Terminar de organizar*.
  **Clic derecho sobre una celda vacía**: *Añadir una entrada en esta celda…* (se pulsa la tecla
  o el botón y queda justo ahí). *Añadir tecla…* del menú general la coloca tras la última entrada
  de la última fila. **Esc** (sin arrastre en curso) termina.
- *Todo en una línea* y *Una por línea* redistribuyen a propósito: dejan las entradas seguidas,
  sin huecos.
- *Filas* apila las líneas de arriba abajo; *Columnas* las coloca de izquierda a derecha.
- Reordenar no reinicia nada: el KPS en curso, el máximo y los totales siguen asociados a cada
  entrada. La captura nunca se detiene durante un arrastre.

### Pestañas

- *Menú › Pestañas* (o clic derecho sobre una pestaña): **Nueva pestaña…**, **Cambiar nombre…**,
  **Mover a la izquierda / derecha**, **Eliminar…**. Clic en una pestaña para verla.
- Cada entrada pertenece a **una sola pestaña** de la instancia: no se puede añadir dos veces (se
  avisa en qué pestaña está). *Entradas › Añadir tecla a «pestaña»…* añade a la pestaña visible.
- **Mover entradas entre pestañas**: arrastra la celda sobre la cabecera de otra pestaña (modo
  *Organizar*) o usa *Mover a pestaña*. La entrada se mueve (no se copia) con todas sus
  pulsaciones. En el mismo modo, arrastrar una cabecera reordena las pestañas.
- **Eliminar una pestaña con entradas** pregunta qué hacer: *Sí* las mueve a otra pestaña, *No*
  deja de supervisarlas (sus conteos se quedan en la memoria del perfil y vuelven si se añaden de
  nuevo), *Cancelar* no hace nada. La última pestaña no se puede eliminar.
- Todas las pestañas capturan a la vez, se vea la que se vea. Con una sola pestaña no se muestra
  la barra de pestañas.
- **Estadísticas independientes por pestaña** (predeterminado: KPS, récord, total e historial de
  cada pestaña) o **compartidas** (todas muestran las del perfil completo). Cada pulsación se
  cuenta una sola vez. Al crear la segunda pestaña, la primera hereda el récord y el historial que
  el perfil tenía hasta entonces.

### Varias instancias

- *Abrir otra instancia* (o ejecutar el `.exe` de nuevo) inicia otro proceso con el mismo
  selector. Cada instancia tiene su perfil, pestañas, estadísticas y ventana, y todas capturan a
  la vez (cada una solo sus entradas), con o sin foco. Cerrar una no afecta a las demás.
- **Un perfil nunca está abierto en dos instancias**: cada instancia lo bloquea con un mutex del
  núcleo con nombre (`Local\KPSCounter-<id>`, donde `<id>` es un hash FNV-1a de la ruta canónica
  del archivo: el mismo archivo por rutas distintas da el mismo bloqueo). Crear el mutex es
  atómico, así que dos aperturas simultáneas no pueden ganar ambas, y Windows lo libera al
  terminar el proceso de cualquier forma (no hay archivos de bloqueo que puedan quedar
  obsoletos). En el selector, los perfiles en uso aparecen como *(en uso — no disponible)*.
- Si Windows no puede crear el bloqueo por cualquier otro motivo, el perfil **no se abre** y se
  muestra el código de error: sin la garantía de exclusión, dos instancias podrían sobrescribir
  las estadísticas una de otra.
- El atajo global solo puede tenerlo una instancia (la primera que lo registra); en las demás el
  menú lo indica como *no disponible*. Cada instancia tiene su icono en la bandeja.

### Ventana

**Ocultar siempre** (activado por defecto): los botones Minimizar y Cerrar (y Alt+F4, *Cerrar
ventana* y el clic en el botón de la barra de tareas) ocultan la ventana igual que el atajo
`Ctrl+Shift+K`: sale de la pantalla y de la barra de tareas, el proceso sigue capturando y el
perfil sigue en uso. Se vuelve a mostrar con el atajo o con el icono de la bandeja. Para cerrar de
verdad: menú › *Salir*.

**Botones de la ventana** (solo se aplican con *Ocultar siempre* desactivado):

| Botón | Opciones (por defecto en negrita) |
|---|---|
| Minimizar (—) | **Minimizar a la barra de tareas** · Ocultar en segundo plano · Preguntar cada vez |
| Cerrar (X) | **Cerrar la aplicación** · Ocultar en segundo plano · Preguntar cada vez |

- *Ocultar en segundo plano* quita la ventana y su botón de la barra de tareas; el proceso sigue
  capturando. *Cerrar la aplicación* es lo mismo que *Salir*: guarda y libera el perfil.
- *Preguntar cada vez* muestra un cuadro con las dos opciones, *Cancelar* y la casilla *Recordar
  mi elección*, que la guarda como opción fija.
- *Salir* del menú y el cierre de Windows (apagado, cierre de sesión) siempre cierran.

*Ocultar siempre* y los botones son opciones globales (`presets\settings.json`), comunes a todos
los perfiles e instancias.

**Modo superpuesto**: con *Fondo transparente* y *Sin bordes* activados a la vez, la barra de
estado deja de mostrar los contadores por dispositivo y el recordatorio del atajo. El punto de
estado de la captura y los avisos se mantienen.

**Cabecera**: los decimales del KPS se dibujan al 75 % del tamaño de la parte entera, alineados por
la línea base; «MÁX.» y «TOT.» van con la etiqueta encima del valor. Al redimensionar, primero se
redistribuye (la etiqueta «KPS» pasa sobre los decimales si no cabe a su lado) y solo después se
reduce el conjunto, sin deformarlo.

**Icono**: `icon/KPS-Icon.ico` (10 tamaños, de 16 a 256 px, generados a partir del dibujo
original de 512×512 `icon/KPS-Icon.png`) va incrustado en el `.exe`; no hace falta ningún archivo
junto a él. El proceso declara su propia identidad en la barra de tareas
(`SetCurrentProcessExplicitAppUserModelID`), así que el botón siempre muestra el icono de la
ventana aunque haya accesos directos antiguos al mismo `.exe` con el icono en caché.

### Opciones

Todas desactivadas por defecto.

| Opción | Se guarda en |
|---|---|
| **Iniciar con Windows (oculto)** | Registro de Windows del usuario (global) |
| **Autoguardado**: solo al cerrar y al cambiar / cada intervalo / después de cada pulsación | Perfil (`configuration.autosave`) |
| **Precisión del KPS**: 1, 2 o 3 decimales | Perfil (`configuration.kps_display`) |

#### Inicio con Windows

- Escribe `"<ruta>\KPS-Counter.exe" --autostart` en
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (valor `KPS-Counter`, sin permisos de
  administrador). Aparece en *Administrador de tareas › Aplicaciones de arranque*.
- El menú muestra el estado real del registro: activado, desactivado o «deshabilitado en el
  Administrador de tareas». Si se deshabilitó desde allí, KPS Counter **nunca** lo vuelve a
  habilitar por su cuenta. Desactivarlo borra únicamente los valores `KPS-Counter`.
- Con `--autostart` se abre **Latest Config** sin mostrar ninguna ventana (queda el icono de la
  bandeja y el atajo). Nunca crea un perfil: si no existe ninguno, o ya está abierto, termina sin
  hacer nada. Si no hay pulsaciones ni cambios, el archivo queda idéntico byte a byte.

#### Autoguardado

- **Solo al cerrar y al cambiar**: al cambiar algo, cada 30 s si hubo pulsaciones y al cerrar.
- **Cada intervalo**: número + unidad (ms, s, min), guardado en milisegundos; de 1 ms a
  59 min 59 s 999 ms (**3 599 999 ms**). Un valor fuera de rango no se acepta (el diálogo explica
  el motivo). Solo escribe si algo cambió.
- **Después de cada pulsación**: cada pulsación supervisada pide un guardado, en orden. El hilo
  de captura solo deja el estado más reciente (nunca espera al disco); un único hilo de guardado
  escribe, así que nunca hay dos escrituras simultáneas del mismo archivo ni un estado antiguo
  escrito sobre uno más reciente.
  - Si el disco sigue el ritmo, **cada pulsación tiene su propia escritura**. En un SSD normal
    una escritura completa tarda unos 4 ms: hasta unas 100–200 pulsaciones por segundo se
    escribe cada una (ver [PERFORMANCE.md](PERFORMANCE.md)).
  - Si no da abasto, las pulsaciones que llegan durante una escritura **se agrupan en la
    siguiente**. Cada escritura contiene los totales completos, así que no se pierde ninguna
    pulsación y la memoria no crece por mucho que dure la ráfaga.
  - Al activarlo se avisa de que puede aumentar mucho la escritura en disco y el uso de CPU.

#### KPS con decimales

El KPS entero cuenta las pulsaciones de la ventana `(t−1 s, t]`; es exacto pero salta de 1 en 1.
La cifra con decimales es una **estimación** de la frecuencia instantánea a partir de las marcas de
tiempo reales (QueryPerformanceCounter):

```
KPS(t) = (n − 1) + cabeza + cola
  n      = pulsaciones en (t−1 s, t]; t₀ = la última anterior a la ventana, t₁ = la más antigua
           dentro, tₙ = la más reciente
  cabeza = (t₁ − (t−1 s)) / (t₁ − t₀)     fracción del intervalo t₀→t₁ que cae dentro (0…1)
  cola   = min(1, (t − tₙ) / ĝ)            ĝ = intervalo medio entre pulsaciones de la ventana
           (cola = 1 si n = 1 o ĝ = 0)
```

- Con un ritmo constante de *f* pulsaciones/s da exactamente *f* (p. ej. 15,3 → «15.30»).
- Siempre está entre n − 1 y n + 1. Sin pulsaciones nuevas **nunca sube**: baja hasta 0.
- Solo afecta a la cifra principal: el KPS por entrada, el máximo, los totales y las estadísticas
  guardadas siguen siendo conteos enteros exactos.
- Se recalcula a 1000 Hz con un temporizador de alta resolución
  (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`, sin espera activa) y solo se repinta cuando cambia la
  cifra. Con la ventana oculta se detiene. El submenú muestra las frecuencias **medidas**: cálculos
  por segundo, fotogramas dibujados por segundo y refresco del monitor.

### Idioma

*Menú › Abrir configuración… › General › Idioma / Language*: **English** (predeterminado) o **Español**. El cambio es inmediato y se
guarda en `presets\settings.json`, común a todas las instancias. Los nombres de perfiles y pestañas
no se traducen. Los textos están en `kps-core/src/i18n_catalog.rs` (una entrada por mensaje con su
texto en cada idioma; añadir un idioma = una columna más y una variante en `Lang`).

### Línea de órdenes

| Opción | Efecto |
|---|---|
| `--presets-dir <carpeta>` | Usa otra carpeta de perfiles. |
| `--preset <archivo.json>` | Abre ese perfil directamente, sin selector. |
| `--config <archivo>` | Un `.json` equivale a `--preset`; un `.ini` del formato antiguo se importa como perfil nuevo (sin modificarlo) y se abre. |
| `--autostart` | Arranque oculto con Latest Config (lo usa *Iniciar con Windows*). |

## Perfiles y memoria

**Carpeta**: `presets\config\` junto a `KPS-Counter.exe` (modo portátil). Si ahí no se puede
escribir (p. ej. en *Archivos de programa*), se usa `%APPDATA%\KPS-Counter\presets\config\`. Las
opciones globales están en `presets\settings.json`.

**Contenido de cada `<nombre>.json`** (`schema_version` 3):

```json
{
  "schema_version": 3,
  "app": "KPS Counter",
  "name": "osu!mania",
  "created_at": "2026-12-01T18:00:00Z",
  "saved_at": "2026-12-01T19:31:05Z",
  "configuration": {
    "tabs": [ { "id": 1, "name": "Tab 1" } ],
    "active_tab": 1,
    "stats_scope": "independent",
    "inputs": [
      { "id": "key:0x002C", "device": "keyboard", "label": "Z",        "tab": 1, "line": 0, "position": 0 },
      { "id": "key:0x0039", "device": "keyboard", "label": "Espacio",  "tab": 1, "line": 0, "position": 1 },
      { "id": "mouse:MB4",  "device": "mouse",    "label": "MB4",      "tab": 1, "line": 1, "position": 1 }
    ],
    "layout": { "orientation": "rows" },
    "compact": false, "borderless": false, "always_on_top": true,
    "transparent_background": false, "click_through": false, "opacity": 100,
    "background_color": "#16181D", "text_color": "#F2F4F8", "accent_color": "#FF66AA",
    "hotkey": { "vk": 75, "mods": 6 },
    "window": { "x": 200, "y": 200, "width": 420, "height": 230 },
    "show_session_stats": false,
    "autosave": { "mode": "off", "interval_ms": 1000, "unit": "s" },
    "kps_display": { "decimals_enabled": false, "decimals": 2 }
  },
  "memory": {
    "total_presses": 1500, "max_kps": 23, "max_kps_at": "2026-12-01T18:05:45Z",
    "per_key": [
      { "input": "key:0x002C", "device": "keyboard", "presses": 1200 },
      { "input": "mouse:MB4",  "device": "mouse",    "presses": 300 }
    ],
    "sessions": 3, "active_seconds": 5400,
    "first_used_at": "2026-12-01T18:00:00Z", "last_used_at": "2026-12-01T19:31:05Z",
    "history": [ { "started_at": "…", "ended_at": "…", "presses": 300, "max_kps": 19 } ],
    "tabs": [ { "id": 1, "max_kps": 23, "max_kps_at": "…", "history": [] } ]
  }
}
```

- Las fechas se guardan en UTC (ISO-8601) y se muestran en hora local.
- Identificadores de entrada: `key:0x00SS` (scan code: posición física; `0xE0SS` para teclas
  extendidas), `mouse:MB1`…`MB5`, `mouse:SCROLL_UP` / `SCROLL_DOWN` / `SCROLL_LEFT` /
  `SCROLL_RIGHT`. `label` es solo informativo y se ignora al leer.
- `tab`, `line` y `position` fijan la distribución: `line` es la línea dentro de su pestaña y
  `position` la **columna** dentro de su línea (con huecos). Una columna repetida o mayor que 63
  se recoloca en la primera celda libre de su fila, con un aviso al abrir.
  `layout.orientation` es `rows` (líneas = filas) o `columns` (líneas = columnas).
- `stats_scope` es `independent` o `shared`; `autosave.mode` es `off`, `interval` o `per_press`.
- `per_key` conserva también entradas que ya no están configuradas. `history` guarda las últimas
  1000 sesiones (los totales no tienen límite).

**Sesión frente a histórico**: al abrir un perfil empieza una sesión nueva; el histórico
(`memory`) se conserva y crece. Cada perfil tiene su propia memoria y su propia distribución.
Cambiar la lista de entradas **no** reinicia las estadísticas (se conservan por entrada).

**Cuándo se guarda** (en un hilo aparte, nunca en el de captura ni en el de la interfaz): al abrir
el perfil, tras cada cambio de preferencias o de estadísticas, cada 30 s si hubo pulsaciones
nuevas, al cambiar de perfil, al salir y al cerrar sesión o apagar Windows, además de lo que
indique el autoguardado. Un cierre inesperado pierde como mucho los últimos 30 s (con el
autoguardado predeterminado).

**Si falla el guardado**:
- Un error de escritura (p. ej. disco lleno) se muestra en un aviso. El archivo y su copia quedan
  intactos y el siguiente guardado lo vuelve a intentar con el estado completo.
- Si el hilo de guardado se detiene de forma inesperada, se reinicia solo, vuelve a guardar el
  estado actual y se avisa. Si no se puede reiniciar, el perfil se guarda directamente al
  cerrarlo y cada 30 s, y el autoguardado por pulsación queda en pausa (también se avisa).

**Integridad**:
- Escritura atómica: `<perfil>.json.tmp` + `sync_all` → copia de la versión anterior del
  archivo en `<perfil>.json.bak` → renombrado del temporal sobre el definitivo.
- Validación campo a campo al cargar: un valor inválido se sustituye por su valor predeterminado y
  se avisa, sin descartar el resto del archivo ni la memoria.
- Recuperación: si el archivo está dañado o falta, se usa la copia `.tmp` (si es válida y al
  menos tan reciente) o la `.bak`. El archivo dañado se conserva como
  `<perfil>.json.damaged-<fecha>` y la copia recuperada pasa a ser el archivo principal. Una
  copia `.bak` dañada nunca sustituye a datos válidos.
- Un archivo de perfil de más de 16 MB no se lee (el mayor que escribe el programa ocupa unos
  6 MB): se trata como un archivo dañado.
- Un archivo de un esquema más reciente no se abre ni se modifica (se indica como «ignorado» en
  el selector, con el motivo).
- *Borrar memoria histórica* guarda antes una copia `<perfil>.json.cleared-<fecha>`.
- *Restablecer preferencias* y *Reiniciar sesión* nunca borran el histórico.
- **Formatos antiguos**: los archivos de los esquemas 1 y 2 se leen sin pérdidas (todas sus
  entradas en una pestaña); antes de reescribirlos se guarda una copia exacta del original
  (`.schema1-<fecha>` / `.schema2-<fecha>`). Si la carpeta de perfiles está vacía, un antiguo
  `%APPDATA%\KPS-Counter\config.ini` se importa como perfil «Configuración anterior» sin
  modificarlo.

## Privacidad y seguridad

- No es un keylogger: las teclas no configuradas se descartan en el hilo de captura tras una
  búsqueda en tabla; no se guarda texto ni el orden de las pulsaciones. En memoria solo se
  conservan contadores y las marcas de tiempo del último segundo.
- Los perfiles contienen solo las entradas elegidas, preferencias visuales y **estadísticas
  agregadas**: totales por entrada, récord, número y duración de las sesiones con sus fechas.
  Nunca qué se escribió ni cuándo se pulsó cada tecla.
- Ratón: solo se leen los indicadores de botones y rueda; la posición y los movimientos del cursor
  se descartan. Raw Input recibe una copia de los eventos: el juego no se ve afectado.
- Sin red, sin telemetría, sin servicios, sin controladores. Inicio automático solo si el usuario
  lo activa (entrada normal y visible en *Aplicaciones de arranque*).
- Siempre visible: ventana y/o icono en la bandeja, y proceso normal en el Administrador de
  tareas. No pide permisos de administrador.
- La asignación de teclas («Añadir tecla…») captura una única pulsación y solo tras pedirlo el
  usuario desde el menú.

## Limitaciones conocidas

- **Requiere Windows 10 u 11 de 64 bits** (usa API de DPI de Windows 10 y la biblioteca estándar
  de Rust actual ya no admite Windows 7/8).
- **Juegos ejecutados como administrador**: Windows (UIPI) no entrega la entrada de una ventana
  elevada a un proceso sin elevar. Ejecuta también KPS Counter como administrador o no contará
  mientras el juego tenga el foco. Las teclas «atascadas» se recuperan solas al volver.
- **Pantalla completa exclusiva**: el overlay no se dibuja encima de juegos en pantalla completa
  exclusiva (no se usa inyección gráfica). Usa el modo *ventana sin bordes* del juego (osu! lo
  ofrece), otro monitor u OBS. El **conteo** funciona igualmente.
- Escritorio seguro (UAC, Ctrl+Alt+Supr, bloqueo): no se recibe entrada mientras está activo.
- **Botones del ratón 6 y siguientes (MB6+)**: la pila estándar del ratón de Windows
  (`mouhid`/`mouclass` → Raw Input `RAWMOUSE`) solo transporta los botones 1–5, aunque el ratón
  declare más, y la colección HID del ratón está abierta en exclusiva por Windows. Los botones
  extra solo son visibles si el software del fabricante los asigna a una tecla (entonces se
  añaden con *Añadir tecla…*). El menú solo ofrece MB1–MB5 e informa de cuántos botones declara
  cada ratón.
- **Coste del ratón**: con alguna entrada del ratón en el perfil, mover el ratón cuesta ≈ 3,7 % de
  un núcleo por cada 1000 movimientos/s. Sin entradas del ratón el coste es 0.
- **Panel táctil**: el desplazamiento con dos dedos de los paneles de precisión no llega como
  rueda en Raw Input y no se cuenta.
- El atajo global solo puede registrarlo una instancia a la vez; con la ventana oculta y el atajo
  registrado por otra instancia, solo se puede mostrar desde el icono de la bandeja.
- Algunos nombres largos de tecla se abrevian con «…».
- Máximo 32 entradas monitorizadas por instancia (entre todas las pestañas) y 32 pestañas. Al
  **añadir o quitar** entradas se reinicia el KPS instantáneo (ventana de 1 s); reordenarlas no.
  Los totales se conservan siempre.
- La zona para crear una columna nueva al arrastrar (justo a la derecha de la última) es
  estrecha. No hay opción de número de columnas: el ancho es la última columna usada.
- Si el proceso se termina a la fuerza, se pierden como mucho las pulsaciones de los últimos 30 s
  (con el autoguardado predeterminado; con *Después de cada pulsación*, como mucho las que
  esperaban a la escritura en curso).

## Licencia

MIT — Copyright (c) 2026 Hailey_SS. Ver [`LICENSE`](../LICENSE).
