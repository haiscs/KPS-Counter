# KPS Counter — manual

Contador de **pulsaciones por segundo (KPS)** para Windows 10/11 x64, pensado para osu!,
osu!mania, Geometry Dash y juegos de ritmo. Escrito en Rust, sin dependencias en tiempo de
ejecución: un único `KPS-Counter.exe` de ~1,3 MB.

Creado por **Hailey_SS** ([@haiscs](https://github.com/haiscs)). Ver [Autoría](#autoría).

## Contenido

- [Funciones](#funciones)
- [Uso](#uso) · [Menú](#menú) · [Ratón](#ratón) · [Organizar entradas](#organizar-entradas-arrastrar-y-soltar)
  · [Pestañas](#pestañas) · [Varias instancias](#varias-instancias) · [Ventana](#ventana)
  · [Opciones](#opciones) · [Idioma](#idioma) · [Línea de órdenes](#línea-de-órdenes)
- [Perfiles y memoria](#perfiles-y-memoria)
- [Arquitectura](#arquitectura) · [Privacidad y seguridad](#privacidad-y-seguridad)
  · [Limitaciones conocidas](#limitaciones-conocidas)
- [Compilar](#compilar) · [Pruebas](#pruebas) · [Autoría](#autoría) · [Licencia](#licencia)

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
| **Apariencia** | Compacto, sin bordes, siempre visible, fondo transparente, ignorar clics del ratón, opacidad y colores de fondo, texto y acento. |
| **Estadísticas** | Resumen de la memoria histórica; estadísticas independientes por pestaña o compartidas; *Mostrar récord y total* (predeterminado) o *Mostrar estadísticas de la sesión*; *Reiniciar sesión* (conserva el histórico); *Borrar memoria histórica…* (con confirmación y copia de seguridad). |
| *Atajo ocultar/mostrar: Ctrl+Shift+K…* | Cambia el atajo global. |
| **Precisión del KPS** | Decimales (1, 2 o 3) y frecuencias medidas. |
| **Autoguardado** | Solo al cerrar y al cambiar / cada intervalo / después de cada pulsación. |
| *Iniciar con Windows (oculto)* · *Ocultar siempre* · **Botones de la ventana** | Ver [Ventana](#ventana) y [Opciones](#opciones). |
| **Language / Idioma** | English o Español. |
| *Restablecer preferencias* · *Salir* | Restablecer conserva las estadísticas. *Salir* guarda y cierra. |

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
  (ver [Mediciones](#mediciones)).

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
- **Después de cada pulsación**: cada pulsación genera su propia solicitud de guardado, en orden,
  sin agruparse ni descartarse. El hilo de captura solo encola (nunca espera al disco); un único
  hilo de guardado escribe todas las solicitudes, así que nunca hay dos escrituras simultáneas del
  mismo archivo ni un estado antiguo escrito sobre uno más reciente. Al activarlo se avisa de que
  supone muchas escrituras en disco.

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

*Menú › Language / Idioma*: **English** (predeterminado) o **Español**. El cambio es inmediato y se
guarda en `presets\settings.json`, común a todas las instancias. Los nombres de perfiles y pestañas
no se traducen. Los textos están en `src/i18n_catalog.rs` (una entrada por mensaje con su texto en
cada idioma; añadir un idioma = una columna más y una variante en `Lang`).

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
indique el autoguardado. Un cierre inesperado pierde como mucho los últimos 30 s.

**Integridad**:
- Escritura atómica: `<perfil>.json.tmp` + `sync_all` → copia de la versión anterior del
  archivo en `<perfil>.json.bak` → renombrado del temporal sobre el definitivo.
- Validación campo a campo al cargar: un valor inválido se sustituye por su valor predeterminado y
  se avisa, sin descartar el resto del archivo ni la memoria.
- Recuperación: si el archivo está dañado o falta, se usa la copia `.tmp` (si es válida y más
  reciente) o la `.bak`. El archivo dañado se conserva como `<perfil>.json.damaged-<fecha>`.
- Un archivo de un esquema más reciente no se abre ni se modifica (se indica como «ignorado» en
  el selector, con el motivo).
- *Borrar memoria histórica* guarda antes una copia `<perfil>.json.cleared-<fecha>`.
- *Restablecer preferencias* y *Reiniciar sesión* nunca borran el histórico.
- **Formatos antiguos**: los archivos de los esquemas 1 y 2 se leen sin pérdidas (todas sus
  entradas en una pestaña); antes de reescribirlos se guarda una copia exacta del original
  (`.schema1-<fecha>` / `.schema2-<fecha>`). Si la carpeta de perfiles está vacía, un antiguo
  `%APPDATA%\KPS-Counter\config.ini` se importa como perfil «Configuración anterior» sin
  modificarlo.

## Arquitectura

```
src/
├── main.rs        Punto de entrada: argumentos, identidad en la barra de tareas, DPI
├── lib.rs
├── keys.rs        Identificador de entrada (tecla / botón / rueda) y RAWKEYBOARD      (sin Win32)
├── mouse.rs       RAWMOUSE: botones 1–5 y muescas de rueda                            (sin Win32)
├── filter.rs      Filtrado: entradas monitorizadas, auto-repetición, teclas atascadas (sin Win32)
├── engine.rs      Motor KPS: ventana deslizante exacta, máximo, totales, reordenación (sin Win32)
├── stats.rs       Sesión por entrada y pestaña; traspaso atómico al histórico         (sin Win32)
├── layout.rs      Cuadrícula (líneas y columnas con huecos): geometría, destino, mover (sin Win32)
├── tabs.rs        Pestañas: entradas, distribución y columnas de cada una             (sin Win32)
├── config.rs      Preferencias del perfil y su validación; lector del INI antiguo     (sin Win32)
├── settings.rs    Opciones globales (idioma, ocultar siempre, botones)                (sin Win32)
├── preset.rs      Perfiles JSON: esquema, validación, guardado atómico, recuperación,
│                  catálogo de la carpeta, hilo de guardado                            (sin Win32)
├── i18n.rs, i18n_catalog.rs  Idiomas y textos (inglés y español)                      (sin Win32)
├── capture.rs     Hilo de captura Raw Input
├── startup.rs     Inicio con Windows (HKCU\…\Run y StartupApproved)
├── ticker.rs      Temporizador periódico de alta resolución en su propio hilo
├── win.rs         Integración con Windows (nombres de tecla, bloqueo de perfiles, fechas…)
└── ui/
    ├── mod.rs     Ventana, bucle de mensajes, comandos, atajo global, perfil activo
    ├── selector.rs Selector de perfiles (New / Latest / Custom)
    ├── render.rs  Dibujo GDI con capas y tiras de dígitos pre-renderizadas
    ├── menu.rs    Menús contextuales
    ├── prompt.rs  Cuadros de diálogo (texto, preguntas)
    ├── interval.rs Diálogo del intervalo de autoguardado
    └── tray.rs    Icono de bandeja e icono de la aplicación (recurso del .exe)
build.rs           Incrusta res/KPS-Counter.manifest, icon/KPS-Icon.ico y la información de versión
```

```
 Teclado ─┐
 Ratón* ──┴► Windows (RIT) ──WM_INPUT──► Hilo de captura (prioridad alta, GetMessage bloqueante)
                                           │ decode_raw / mouse::button_events / WheelAccumulator
                                           │   → PressFilter → SessionStats.register(t)
                                           │ (Mutex O(1))        └► held_mask (atómico)
                                           └─PostMessage (agrupado)─► Hilo de interfaz
                                                 snapshot(now) + memoria del perfil → GDI
                                                 cada 30 s / cambios / salida ─► Hilo de guardado
                                                                       └ <perfil>.json (atómico)
 * solo registrado mientras el perfil monitoriza alguna entrada del ratón
```

### Decisiones técnicas

| Decisión | Motivo |
|---|---|
| **Raw Input + `RIDEV_INPUTSINK`** en una ventana «solo mensajes» | API oficial para leer el teclado en segundo plano. Un hook `WH_KEYBOARD_LL` se ejecuta *dentro* de la cadena de entrada del sistema: si se retrasa, retrasa el teclado de todas las aplicaciones, y los antitrampas suelen vigilarlo. Raw Input solo recibe una copia. |
| **Scan code** como identidad de tecla (`0x2C`, `0xE01C`…) | Posición física, independiente de la distribución; distingue LShift/RShift, Intro/Intro numérico, flechas/teclado numérico. Las etiquetas sí usan la distribución activa. |
| **Filtro por transición** suelta→pulsada con máscara de bits | La auto-repetición genera `WM_INPUT` de pulsación repetidos: solo cuenta el primero. Búsqueda O(1) en una tabla; las teclas no configuradas se descartan sin almacenarse. |
| **Reconciliación** con `GetAsyncKeyState` cada 250 ms *solo mientras hay teclas pulsadas* | Si se pierde la liberación (UAC, ventana elevada, bloqueo, teclado desconectado) la tecla se liberaría sola. Solo se revisan teclas sin eventos durante ≥150 ms, para no liberar nunca una tecla mantenida que sigue auto-repitiéndose. |
| **Ventana deslizante exacta** `(t−1 s, t]` con cola FIFO e índices incrementales | KPS, KPS por entrada y máximo exactos con coste O(1) amortizado; el máximo se evalúa en cada pulsación, no en cada fotograma. `Instant` = QueryPerformanceCounter (<1 µs). Capacidad reservada: sin asignaciones en la ruta crítica. |
| **Marca temporal en el hilo de captura** con prioridad `HIGHEST` | El hilo pasa casi todo el tiempo bloqueado; cuando llega un evento debe ejecutarse enseguida aunque el juego sature la CPU. |
| **Win32 + GDI** en lugar de egui/iced/Electron | Sin contexto OpenGL/Direct3D que compita con el juego; ~3,5 MB de RAM privada; el overlay usa estilos nativos (`WS_EX_LAYERED`, `WS_EX_TRANSPARENT`, `HWND_TOPMOST`). |
| **Repintado por eventos** + temporizador al instante exacto en que caduca la pulsación más antigua + límite de 1 fotograma / 10 ms | 0 % de CPU en reposo; en ráfagas no se repinta más de lo que puede mostrar el monitor. La precisión del conteo no depende del repintado. |
| **Capa estática + tiras de dígitos pre-renderizadas** | Rasterizar texto con GDI costaba ~0,5 ms por fotograma; así un fotograma son copias de mapas de bits (~0,2 ms en total). |
| **Dependencias: `windows-sys` + `serde_json`** | `windows-sys`: solo declaraciones FFI. `serde_json` vía `serde_json::Value` (sin derive) para validar campo a campo y no perder la memoria por un solo valor inválido. |
| **Memoria base inmutable + sesión** | Cada guardado escribe `memoria cargada + sesión en curso`; guardar varias veces nunca duplica pulsaciones. Retirar la sesión ocurre bajo el mismo mutex que la captura: nada se pierde ni se cuenta dos veces. |
| **Hilo de guardado** | `sync_all` puede tardar decenas de ms; nunca bloquea la interfaz ni la captura. |
| **Ratón en el mismo identificador que las teclas** (`KeyId` con espacios `0xF1NN` botones, `0xF2NN` rueda) | Filtro, motor, estadísticas, memoria y JSON tratan igual teclas y ratón. Máximo de entradas: 32 (máscara `u32`). |
| **Registro del ratón bajo demanda** | Raw Input no permite pedir solo botones: con el ratón registrado, cada movimiento (hasta 1000–8000/s) despierta el hilo de captura. Se registra solo si el perfil tiene entradas del ratón. |
| **Rueda por muescas** (acumulador de `WHEEL_DELTA` por eje) | Las ruedas de alta resolución envían fracciones de muesca; contar eventos las inflaría. |
| **Clics sobre ventanas propias ignorados** (`WindowFromPoint` + proceso, solo en pulsaciones) | Organizar las entradas o usar el menú no debe sumar MB1/MB2. Las liberaciones sí se procesan para no dejar un botón «atascado». |
| **Cuadrícula con columnas por entrada** (`layout::fit`) | La columna va asociada a la entrada, no a su índice: sobrevive a cualquier operación y nada se compacta. Columnas repetidas o fuera de rango van a la primera celda libre, con aviso. |
| **Arrastre transaccional sobre geometría fija** | El destino se calcula siempre con la distribución original: el mismo punto da siempre el mismo destino, sin saltos. `layout::apply` devuelve una distribución nueva o nada; se adopta solo al soltar y se guarda una vez. Si la configuración cambió durante el arrastre, el resultado se descarta. |
| **Reordenar sin reiniciar** (`KpsEngine::permute`, `SessionStats::snapshot_for`) | Si el conjunto de entradas no cambia, el motor solo permuta sus contadores; nunca se pinta el número de una entrada bajo el nombre de otra. |
| **Bloqueo de perfiles con mutex con nombre** | Atómico entre procesos y liberado por Windows al terminar el proceso: sin archivos de bloqueo obsoletos. |
| **Selector con controles nativos** (EDIT, BUTTON, ListView) | Sin framework; el manifiesto incrustado activa Common Controls 6 para el aspecto moderno. |

### Uso de `unsafe`

Limitado a las llamadas FFI a Win32 (`capture.rs`, `startup.rs`, `ticker.rs`, `win.rs`, `ui/*`).
Cada bloque lleva un comentario `// SAFETY:` con su justificación. Los módulos de lógica (`keys`,
`mouse`, `filter`, `engine`, `stats`, `layout`, `tabs`, `config`, `settings`, `preset`) no
contienen `unsafe`. El estado de las ventanas vive en `thread_local!` + `RefCell`; los bucles
modales (menús, diálogos) se ejecutan sin préstamos activos.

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
- Si el proceso se termina a la fuerza, se pierden como mucho las pulsaciones de los últimos 30 s.

## Compilar

Requisitos: Windows 10/11 x64, [Rust estable](https://rustup.rs) (1.77 o posterior) con el
toolchain `stable-x86_64-pc-windows-msvc`, y **Visual Studio Build Tools 2022** con la carga de
trabajo *Desarrollo para el escritorio con C++* (aporta el enlazador y el Windows SDK).

```powershell
winget install Rustlang.Rustup
```

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

```powershell
cargo build --release --target x86_64-pc-windows-msvc
```

El ejecutable queda en `target\x86_64-pc-windows-msvc\release\KPS-Counter.exe`.
`.cargo/config.toml` enlaza el CRT de forma estática (`+crt-static`), así que **no necesita** el
Visual C++ Redistributable ni Rust en el equipo de destino. Solo depende de DLL del sistema.

`build.rs` no usa crates: pasa `/MANIFEST:EMBED` al enlazador y genera un `.res` (icono + versión)
que link.exe enlaza directamente. Los `.ico` de `icon/` (sin subcarpetas) se incrustan tal cual;
si no hay ninguno o alguno está dañado, la compilación falla con un mensaje claro.

Perfil `release`: `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `strip = "symbols"`. No
se usa `target-cpu=native` para que el binario funcione en cualquier CPU x86-64. Se mantiene
`panic = "unwind"`: un fallo en el hilo de captura se muestra como «Captura inactiva» en lugar de
cerrar la aplicación.

GitHub Actions (`.github/workflows/build.yml`) comprueba el formato y clippy, ejecuta las pruebas,
compila y publica el `.exe` como artefacto en cada push.

## Pruebas

```powershell
# Pruebas unitarias y de integración (no necesitan escritorio):
cargo test --release --target x86_64-pc-windows-msvc
# Incluye las pruebas con Raw Input real (inyectan F22–F24 con SendInput; requieren sesión interactiva):
cargo test --release --target x86_64-pc-windows-msvc -- --include-ignored
```

| Requisito | Pruebas |
|---|---|
| Precisión de la ventana de 1 s | `engine::window_is_exactly_one_second`, `next_change_points_to_oldest_expiry`, `matches_brute_force_on_random_sequences` |
| Conteo individual y simultáneo | `engine::counts_per_key_and_simultaneous_presses`, `filter::simultaneous_keys_are_independent`, `raw_input_end_to_end` |
| Auto-repetición, pulsar/soltar/pulsar | `filter::autorepeat_counts_once`, `press_release_press_counts_twice`, `pipeline::realistic_stream_with_autorepeat_noise_and_unmonitored_keys` |
| Recuperación tras perder el foco | `filter::reconcile_recovers_stuck_key_after_focus_loss`, `reconcile_never_releases_a_key_that_is_still_repeating` |
| Ráfagas y sesiones largas | `engine::intense_burst_is_exact_and_does_not_reallocate` (10⁶ eventos a 2000 KPS), `long_session_is_stable` (12 h simuladas), `raw_input_sustained_1000_kps_loses_nothing` |
| Ratón | `mouse::*` (botones, varias transiciones, ruedas estándar y de alta resolución), `raw_input_mouse_buttons_and_wheel` (Raw Input real) |
| Perfiles JSON | `preset::json_roundtrip_preserves_configuration_and_memory`, `invalid_fields_fall_back_without_losing_memory`, `rejects_non_presets_damaged_and_newer_files`, `atomic_write_keeps_backup_and_recovers`, `session_merge_does_not_double_count`, `history_is_bounded` |
| Formatos antiguos | `preset::schema1_files_are_migrated_without_losses`, `schema2_presets_get_one_default_tab_without_losing_anything`, `legacy_ini_is_imported_without_touching_it` |
| Cuadrícula y arrastre | `layout::fit_keeps_gaps_and_never_compacts`, `example_num1_num2_num3_move_under_num4_num5_num6`, `moving_into_an_empty_cell_or_swapping_moves_nothing_else`, `random_moves_never_lose_duplicate_or_overlap_entries` (20 000 movimientos), `targets_follow_the_cursor`, `same_point_always_gives_same_target`; `preset::columns_with_gaps_load_as_saved_and_bad_ones_go_to_the_first_free_cell` |
| Pestañas | `tabs::*`, `stats::tabs_keep_their_own_stats_and_moved_entries_carry_their_counts`, `preset::tab_memory_takes_its_share_of_each_session_once` |
| Reordenar sin mezclar estadísticas | `engine::permute_keeps_window_totals_and_max`, `stats::snapshot_for_a_newer_order_never_mixes_entries` |
| Autoguardado | `preset::per_press_*` (2000 solicitudes → 2000 escrituras, orden, sin escribir otro perfil), `config::interval_conversion_and_limits` |
| KPS con decimales y temporizador | `engine::fractional_kps_*`, `ticker::one_millisecond_ticker_reaches_about_1000_hz` |
| Inicio con Windows | `startup::*`; `real_registry_roundtrip` (`--ignored`, registro real) |
| Varias instancias | `instances::*` (proceso hijo real, 8 hilos simultáneos → un único ganador, proceso terminado → bloqueo liberado, rutas distintas → misma identidad) |
| Idiomas | `i18n::every_message_is_translated_with_the_same_placeholders` |

`examples/stress_input.rs` genera carga para medir el consumo:
`cargo run --release --example stress_input -- <eventos/s> <segundos> [mouse]`.

### Mediciones

Medidas durante el desarrollo con el `.exe` release en un portátil i3-1215U con Windows 11 y el
foco en otra ventana. CPU medida con `QueryProcessCycleTime` y expresada como % de **un** núcleo:

| Escenario | Perfil solo teclado | Perfil teclado + ratón | RAM privada |
|---|---|---|---|
| Reposo | 0 % | 0 % | 3,5 MB |
| 20 KPS | 1,1 % | 1,2 % | 3,5 MB |
| 60 KPS | 3,6 % | 3,6 % | 3,5 MB |
| 1000 KPS (estrés) | 18,4 % | 18,5 % | 3,5 MB |
| Ratón en movimiento, 1000 movimientos/s | 0,3 % | **3,7 %** | 3,5 MB |

En todas las cargas se contaron todas las pulsaciones aceptadas por el sistema (10 001 de
10 001). Con *Precisión del KPS* activa, el cálculo a 1000 Hz añade ≈ 1 % visible y ≈ 0,04 %
oculto. En sesiones largas, memoria, handles y objetos GDI/USER se mantienen constantes.

## Autoría

- **Autora y creadora:** Hailey_SS — GitHub [@haiscs](https://github.com/haiscs).
  Diseño, especificación, dirección y pruebas del proyecto KPS Counter.
- **Colaborador:** Claude (asistente de IA de Anthropic), que participó en la implementación, las
  pruebas automáticas y la documentación bajo la dirección de Hailey_SS.

Los componentes de terceros conservan su autoría y licencias propias:

- [Rust](https://www.rust-lang.org) y su biblioteca estándar (The Rust Project, MIT/Apache-2.0).
- [`windows-sys`](https://crates.io/crates/windows-sys) (Microsoft, MIT/Apache-2.0): enlaces a la
  API de Windows.
- [`serde_json`](https://crates.io/crates/serde_json) (sus autores, MIT/Apache-2.0): JSON.
- La API Win32 (Raw Input, GDI, Common Controls) pertenece a Windows (Microsoft).

## Licencia

MIT — Copyright (c) 2026 Hailey_SS. Ver [`LICENSE`](../LICENSE).
