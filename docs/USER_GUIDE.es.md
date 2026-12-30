# KPS Counter — guía de usuario

[English](USER_GUIDE.md) · **Español**

Contador de **pulsaciones por segundo (KPS)** para Windows 10/11 x64, pensado para osu!,
osu!mania, Geometry Dash y juegos de ritmo. Un único `KPS-Counter.exe` portátil de ~2,3 MB, sin
instalación ni dependencias.

Esta guía explica cómo usarlo. Para el funcionamiento interno, consulta
[ARCHITECTURE.md](ARCHITECTURE.md) (diseño), [PERFORMANCE.md](PERFORMANCE.md) (mediciones) y
[TESTING.md](TESTING.md) (pruebas). Los cambios de cada versión están en
[CHANGELOG.md](../CHANGELOG.md).

## Contenido

- [Funciones](#funciones)
- [Uso](#uso) · [Menú](#menú) · [Configuración](#configuración) · [Ratón](#ratón) · [Organizar entradas](#organizar-entradas-arrastrar-y-soltar)
  · [Prueba de tapping](#prueba-de-tapping) · [En el overlay](#en-el-overlay) · [Aviso de récord y atajo de reinicio](#aviso-de-récord-y-atajo-de-reinicio)
  · [Imágenes y vídeo](#imágenes-y-vídeo) · [Cambio automático de perfil](#cambio-automático-de-perfil)
  · [OBS](#obs-browser-source) · [Historial y gráficas](#historial-y-gráficas) · [Actualizaciones](#actualizaciones)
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
- **Prueba de tapping** con KPS medio y máximo, BPM, consistencia (ms o UR estilo osu!) y su
  propio historial.
- En el overlay: **gráfica de KPS en vivo**, **duración** de la última pulsación, **balance mano
  izquierda/derecha** y **mapa de calor** que colorea las cifras según la velocidad.
- **Aviso de récord** (destello y/o un sonido propio), **atajo para reiniciar la sesión**
  opcional y **temas**.
- **Imágenes y vídeo**: imagen de fondo y de cada tecla (PNG, JPG, GIF animado, MP4).
- **Cambio automático de perfil** según el programa en primer plano, **salida para OBS**
  (Browser Source), **ventana de historial** con gráficas y **exportación a CSV**.
- Inicio con Windows en modo oculto, autoguardado configurable, **actualizaciones desde GitHub**
  (opcionales) e interfaz en inglés o español.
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
| **Perfil: …** · *Cambiar de perfil…* · *Renombrar perfil…* · *Abrir otra instancia* | Guarda el perfil actual y vuelve al selector; cambia el nombre del perfil (sus imágenes también se renombran; el archivo conserva su nombre); abre otra instancia con su propio selector. |
| *Ocultar* / *Mostrar* | Igual que el atajo global. |
| **Entradas** | *Añadir tecla…* (pulsa la tecla; Esc cancela), *Añadir botón del ratón* (MB1–MB5), *Añadir rueda del ratón* (arriba, abajo, izquierda, derecha), *Ajustes generales…*: una ventana con la lista completa de entradas (`KEY: Z`, `MOUSE: MB4`…) para añadir, *Cambiar tecla…*, mover a otra pestaña, *Quitar* o *Restablecer entradas (Z, X)…*. También está en *Abrir configuración… › Este perfil*. |
| **Pestañas** | *Nueva pestaña…*, abrir, *Cambiar nombre…*, *Mover a la izquierda / derecha*, *Eliminar…*. |
| **Disposición** | *Organizar arrastrando*, *Paso completo* / *Paso de 1/2* / *Paso de 1/4*, *Filas* / *Columnas*, *Todo en una línea*, *Una por línea*. |
| **Estadísticas** | Resumen de la memoria histórica; *Historial y gráficas…* (ver [Historial y gráficas](#historial-y-gráficas)); *Reiniciar sesión* (conserva el histórico); *Borrar memoria histórica…* (con confirmación y copia de seguridad). |
| *Prueba de tapping…* / *Cerrar la prueba de tapping* | Inicia una [prueba de tapping](#prueba-de-tapping) o cancela la que está en curso. |
| *Abrir configuración…* | Abre la ventana de [Configuración](#configuración). |
| *Salir* | Guarda y cierra. |

### Configuración

*Menú › Abrir configuración…* abre una ventana con todas las preferencias. Los cambios se aplican al
momento.

| Página | Contenido |
|---|---|
| **Este perfil** (se guarda en el perfil) | Ventana: compacto, sin bordes, siempre visible, fondo transparente, ignorar clics del ratón, opacidad. Estadísticas: independientes por pestaña o compartidas; récord y total (predeterminado) o solo esta sesión; decimales (1, 2 o 3) con las frecuencias medidas. Autoguardado (solo al cerrar y al cambiar / con un intervalo fijo / después de cada pulsación) y su intervalo. Atajo ocultar/mostrar (*Cambiar…* y pulsa el atajo nuevo). Número de entradas y *Ajustes generales…* (la ventana de entradas). *Restablecer las preferencias del perfil…* (conserva las estadísticas). |
| **Funciones** (se guarda en el perfil) | Prueba de tapping: factor de BPM (con los ajustes 1/2 … 1/8), decimales del BPM, consistencia en ms, UR o ambas. En el overlay: gráfica en vivo y su duración (10–30 s), duración de la pulsación, balance de manos y *Mano de cada tecla…*. Mapa de calor: cifra de cada tecla, cifra grande, velocidad de transición (7–15 fps) y *Colores y niveles…*. |
| **Extras** (se guarda en el perfil) | Aviso de récord (destello, sonido, *Archivo de sonido…*, *Probar*). Atajo para reiniciar la sesión (*Cambiar…*, *Quitar*). Programa para el cambio automático de perfil. Imagen de fondo e imagen de cada tecla. |
| **Colores** (se guarda en el perfil) | Fondo, texto y acento, cada uno en RGB (0–255) y en HEX (`#RRGGBB` o `#RGB`); al escribir en uno se actualizan el otro y la ventana. *Por defecto* restablece cada color. *Tema* + *Aplicar tema* pone de una vez los tres colores y los del mapa de calor (Predeterminado, Medianoche, Bosque, Atardecer, Monocromo, Claro); todo sigue siendo editable. |
| **General** (`settings.json`, para todos los perfiles) | *Idioma / Language*, *Iniciar con Windows (oculto)*, *Ocultar siempre*, botones Minimizar y Cerrar (ver [Ventana](#ventana) y [Opciones](#opciones)), [actualizaciones](#actualizaciones). Para todos los perfiles: cambio automático de perfil, salida para OBS y su puerto, imagen universal. |

### Prueba de tapping

*Menú › Prueba de tapping…* pide la duración en segundos (1–300; 10 por defecto). Cuentan todas
las teclas del perfil.

1. Cuenta atrás de 3 segundos y **GO!**. El tiempo empieza con tu **primera pulsación**, así no
   se pierde el principio.
2. Mientras dura, el overlay muestra el tiempo que queda, las pulsaciones y el KPS actual.
3. Al terminar muestra el **KPS medio**, el **KPS máximo** (mejor ventana de 1 s), el **BPM**
   (`KPS × factor`), las pulsaciones y la **consistencia**: la desviación típica del tiempo entre
   pulsaciones en ms y/o el *unstable rate* (esa desviación × 10, como en osu!).
4. El resultado **se guarda en el historial del perfil** (`memory.taps`, últimas 1000 pruebas).
   Haz clic en el resultado para cerrarlo.

Clic derecho › *Cerrar la prueba de tapping* la cancela en cualquier momento (no se guarda nada).
El factor (15 por defecto = negras a 1/4, streams de semicorcheas) y sus decimales se ajustan en
*Configuración › Funciones*.

### En el overlay

Todo desactivado por defecto, en *Configuración › Funciones*:

- **Gráfica de KPS en vivo**: una línea con el KPS total de los últimos 10–30 s, muestreado 10
  veces por segundo, en la cabecera junto a la cifra grande.
- **Duración de la pulsación**: cada celda muestra cuánto se mantuvo su última pulsación (en ms
  o s), útil para long notes.
- **Balance de manos**: la barra de estado muestra `L xx % · R yy %` de las pulsaciones de la
  sesión. Por defecto cada fila se divide en dos mitades (mitad izquierda → mano izquierda) y los
  botones del ratón cuentan como mano derecha; *Mano de cada tecla…* fija cualquier tecla a
  izquierda o derecha.
- **Mapa de calor**: la cifra de cada tecla y/o la cifra grande cambian de color con el KPS en
  vivo. Los colores se mezclan suavemente entre niveles (2–8 niveles, cada uno con su KPS y su
  color; *Colores y niveles…*). La transición se redibuja 7–15 veces por segundo mientras el mapa
  de calor está activo (algo más de CPU); nunca pinta encima de las imágenes: tiñe las cifras.

### Aviso de récord y atajo de reinicio

- **Al superar el récord** (*Configuración › Extras*): un **destello** (un marco del color de
  acento durante 0,7 s) y/o un **sonido**. El sonido es siempre **un archivo propio**, `.wav` u
  `.ogg` (Ogg Vorbis, decodificado por el propio KPS Counter; hasta un minuto aproximadamente).
  *Probar* lo reproduce. Se compara con el récord que tenía el perfil al abrirlo, como mucho una
  vez cada 1,5 s; un perfil sin récord todavía no avisa.
- **Atajo para reiniciar la sesión** (opcional, ninguno por defecto): un atajo global como el de
  ocultar/mostrar (con Ctrl, Alt, Mayús o Win) que hace *Estadísticas › Reiniciar sesión*. No
  puede ser igual que el de ocultar/mostrar. Mientras se asigna un atajo, ninguno de los dos
  actúa.

### Imágenes y vídeo

*Configuración › Extras › Imagen o vídeo*: PNG, JPG, GIF animado o MP4.

- **Imagen de fondo**: llena la ventana detrás de todo. **Imagen de cada tecla**: llena la celda
  de esa tecla (*Elegir la imagen de cada tecla…*). Una tecla pulsada se resalta con el color de
  acento; el mapa de calor tiñe las cifras por encima.
- El archivo elegido **se copia** a `presets\assets-for-presets\<perfil>-Assets\` con un nombre
  fijo (`preset-<perfil>.<ext>` para el fondo, `preset-<perfil>-<tecla>.<ext>` para las teclas).
  El original se puede mover o borrar después. Renombrar el perfil renombra la carpeta y los
  archivos.
- **Imagen universal** (*General*, para todos los perfiles): `presets\assets-for-presets\_Universal-Assets\universal.<ext>`,
  que se usa como fondo de cualquier perfil con *Imagen de fondo* activada pero sin imagen propia.
- Los GIF se reproducen con sus propios tiempos. El **MP4** se decodifica con Media Foundation de
  Windows y se repite en bucle, sin sonido; al elegir uno se avisa de que un vídeo se decodifica
  continuamente y usa más GPU y CPU (para una imagen fija es mejor un PNG). Las imágenes de más de
  1920 px por lado (vídeo: 1280 px) se reducen al cargarlas; se aceptan archivos de hasta 512 MB.
- Con imágenes, *Fondo transparente* sigue funcionando: el color clave solo se aplica donde no hay
  imagen.

### Cambio automático de perfil

1. En cada perfil, *Configuración › Extras › Programa de este perfil*: el nombre del ejecutable
   (por ejemplo `osu!.exe`; también vale una ruta completa, solo se guarda el nombre).
2. Activa *Configuración › General › Cambiar de perfil automáticamente según el programa en primer
   plano*.

Cada segundo, KPS Counter mira el programa en primer plano. Cuando el mismo programa sigue delante
durante dos comprobaciones y otro perfil de la carpeta lo tiene asociado, se abre ese perfil
(guardando el actual). Al salir de ese programa, vuelve al perfil anterior. No cambia nada
mientras hay una ventana o un diálogo de KPS Counter delante, mientras dura una prueba de tapping
o si ese perfil está abierto en otra instancia.

### OBS (Browser Source)

*Configuración › General › Salida para OBS*: KPS Counter sirve una copia exacta del overlay en
`http://127.0.0.1:7317/` (puerto 1024–65535, 7317 por defecto). En OBS añade una fuente
**Navegador** con esa dirección y el tamaño de la ventana. La página muestra `/frame.png`,
refrescada hasta ~30 veces por segundo, con fondo transparente si *Fondo transparente* está
activado.

- Solo escucha en `127.0.0.1` (no se puede acceder desde otros equipos), solo responde a `GET` y
  rechaza las peticiones cuyo `Host` no sea local.
- Se sigue actualizando con la ventana oculta o minimizada (desde la 2.1.1), incluidos los
  decimales, la gráfica, el mapa de calor, los GIF y los vídeos.

### Historial y gráficas

*Menú › Estadísticas › Historial y gráficas…* abre una ventana con tres gráficas:

- **Evolución del récord (por sesión)**: el mejor récord alcanzado hasta cada sesión (últimas 1000
  sesiones).
- **Pulsaciones por día**: barras con las pulsaciones de cada día (hora local).
- **Pruebas de tapping**: KPS medio (acento) y KPS máximo (gris) de cada prueba.

*Exportar CSV* guarda `Sesiones…` (inicio, fin, duración, pulsaciones, KPS máximo), `Totales por
tecla…` (entrada, etiqueta, pulsaciones) o `Tapping…` (cada prueba con sus resultados). Los
archivos van en UTF-8 con BOM y fechas en UTC, así Excel y LibreOffice los abren directamente.

### Actualizaciones

La primera vez que KPS Counter se inicia con ventana, pregunta cómo recibir las versiones nuevas.
La respuesta se puede cambiar después en *Configuración › General › Actualizaciones*:

| Opción | Comportamiento |
|---|---|
| Desactivado (nunca preguntar) | Nunca se conecta. |
| Desactivado (preguntar si hay versión nueva) | Al iniciarse comprueba; si hay una versión más nueva, pregunta antes de descargar nada. |
| Activado (descargar y preguntar antes de aplicar) | Descarga la versión nueva y pregunta antes de sustituir el programa. |
| Siempre (descargar, aplicar y reiniciar) | Descarga, sustituye y se reinicia solo (también cuando se inicia oculto con Windows). |

- Consulta la última release de `haiscs/KPS-Counter` en GitHub por HTTPS. Sin conexión o sin
  versión nueva no dice nada.
- La descarga solo se acepta si su **SHA-256** coincide con el publicado en la release y el
  archivo es un programa de Windows. La versión actual se conserva como `KPS-Counter.exe.bak`
  junto a la nueva; los perfiles no se tocan.
- Si algo falla, no se sustituye nada (o se vuelve a poner la versión anterior), el programa sigue
  funcionando y los detalles quedan en `update_log\log-upd-KPS-<versión>` junto al `.exe`.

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
barra de estado indica «Organizando: arrastra o estira por un borde · Esc: terminar».

- **Cuadrícula con posiciones fijas**: cada entrada guarda su fila y su **columna**. Los huecos se
  respetan y nada se compacta hacia la izquierda: Num 1 puede quedar en la columna 5 aunque la 4
  esté vacía. La cuadrícula va de la primera columna usada a la última.
- **Paso** (menú *Disposición*): *Paso completo* (predeterminado) mueve y estira las entradas de
  casilla en casilla; *Paso de 1/2* y *Paso de 1/4* permiten colocarlas a media casilla o a un
  cuarto, por ejemplo para desplazar una fila media tecla como en un teclado real. Cambiar el
  paso no mueve nada: las entradas se quedan exactamente donde están.
- **Estira** una entrada arrastrando cualquiera de sus **cuatro bordes**: izquierdo o derecho
  (ancho), superior o inferior (alto); sobre el borde, el cursor cambia a ↔ o ↕. El borde opuesto
  no se mueve. Crece o encoge en pasos del paso elegido (1, 1½, 1¾ casillas…), desde 1 casilla
  hasta 8 de ancho y 4 de alto, y muestra su tamaño nuevo (`1¾ × 1`). Las letras miden lo mismo
  que en una casilla normal.
- **Arrastra** una entrada en cualquier dirección (a partir de unos píxeles de movimiento; un clic
  no mueve nada). Su celda queda vacía, una copia sigue al cursor y un **contorno** marca dónde
  quedaría (con su tamaño):
  - un sitio **libre** → la entrada se coloca ahí, ajustada al paso elegido en los dos sentidos:
    con *Paso de 1/2* o *de 1/4* también puede quedar media casilla o un cuarto más arriba o más
    abajo que su fila;
  - celda **ocupada** → las dos entradas se **intercambian**;
  - a la **izquierda de la primera columna o a la derecha de la última** (hasta una casilla más
    allá) → la cuadrícula crece por ese lado;
  - cerca del borde superior o inferior de una fila (izquierdo o derecho de una columna), una
    barra de lado a lado → **línea nueva**, en la misma columna; también por encima de la primera
    fila y por debajo de la última;
  - sobre la cabecera de otra pestaña → la entrada se mueve a esa pestaña.
- **Una entrada que estorba** pasa a la **fila siguiente**, al hueco más cercano (o a la **columna
  siguiente**, si estiras hacia arriba o hacia abajo). Si no hay sitio en ninguna, se crea una
  nueva al final. Mientras arrastras se ve adónde iría; si vuelves atrás, recupera su sitio.
  Ninguna otra entrada se mueve.
- **La ventana y el tamaño de las casillas no cambian hasta que sueltas**. Una fila o columna que
  aún no existe se muestra como una barra en ese borde.
- **Suelta** para aplicar el cambio. Solo entonces se modifica la distribución, y se guarda una
  sola vez. Soltar lejos de la zona de entradas, pulsar **Esc**, hacer **clic derecho**, ocultar
  la ventana o pasar el foco a otra ventana **cancela** el arrastre sin cambiar nada.
- Las líneas que quedan vacías desaparecen, y también el espacio vacío en cualquier lado de la
  cuadrícula: si estiras una entrada más allá de la primera columna y luego la encoges, las
  columnas que se añadieron se quitan. Los huecos entre entradas se respetan. La cuadrícula se adapta al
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
  *Organizar*) o elige otra *Pestaña* en *Entradas › Ajustes generales…*. La entrada se mueve (no se copia) con todas sus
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
  cifra. Con la ventana oculta se detiene, salvo con la salida para OBS activa. El submenú muestra las frecuencias **medidas**: cálculos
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
| `--wait-pid <id>` | Espera (hasta 15 s) a que termine ese proceso antes de arrancar; se usa al reiniciar tras una actualización. |

## Perfiles y memoria

**Carpeta**: `presets\config\` junto a `KPS-Counter.exe` (modo portátil). Si ahí no se puede
escribir (p. ej. en *Archivos de programa*), se usa `%APPDATA%\KPS-Counter\presets\config\`. Las
opciones globales están en `presets\settings.json`, y las imágenes copiadas en
`presets\assets-for-presets\`.

**Contenido de cada `<nombre>.json`** (`schema_version` 5):

```json
{
  "schema_version": 5,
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
      { "id": "key:0x0039", "device": "keyboard", "label": "Espacio",  "tab": 1, "line": 0, "position": 4,
        "width": 6, "height": 4 },
      { "id": "mouse:MB4",  "device": "mouse",    "label": "MB4",      "tab": 1, "line": 1, "position": 2 }
    ],
    "layout": { "orientation": "rows", "spacing": "full" },
    "compact": false, "borderless": false, "always_on_top": true,
    "transparent_background": false, "click_through": false, "opacity": 100,
    "background_color": "#16181D", "text_color": "#F2F4F8", "accent_color": "#FF66AA",
    "hotkey": { "vk": 75, "mods": 6 },
    "window": { "x": 200, "y": 200, "width": 420, "height": 230 },
    "show_session_stats": false,
    "autosave": { "mode": "off", "interval_ms": 1000, "unit": "s" },
    "kps_display": { "decimals_enabled": false, "decimals": 2 },
    "features": {
      "tapping": { "seconds": 10, "bpm_factor": 15.0, "bpm_decimals": 2, "consistency": "both" },
      "live_graph": { "enabled": false, "seconds": 20 },
      "hold_time": false,
      "hands": { "show": false, "marks": [ { "input": "key:0x002C", "hand": "left" } ] },
      "heatmap": { "per_key": false, "universal": false, "fps": 10,
                   "levels": [ { "kps": 0, "color": "#F2F4F8" }, { "kps": 8, "color": "#FFD166" } ] },
      "record_alert": { "flash": false, "sound": false, "sound_file": "" },
      "reset_hotkey": null,
      "auto_switch_exe": "",
      "images": { "background": false, "cells": false }
    }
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
    "tabs": [ { "id": 1, "max_kps": 23, "max_kps_at": "…", "history": [] } ],
    "taps": [ { "at": "…", "seconds": 10, "presses": 120, "avg_kps": 12.0, "max_kps": 14,
                "bpm": 180.0, "interval_sd_ms": 9.5 } ]
  }
}
```

- Las fechas se guardan en UTC (ISO-8601) y se muestran en hora local.
- Identificadores de entrada: `key:0x00SS` (scan code: posición física; `0xE0SS` para teclas
  extendidas), `mouse:MB1`…`MB5`, `mouse:SCROLL_UP` / `SCROLL_DOWN` / `SCROLL_LEFT` /
  `SCROLL_RIGHT`. `label` es solo informativo y se ignora al leer.
- `tab`, `line` y `position` fijan la distribución: `line` es la línea dentro de su pestaña y
  `position` dónde empieza la entrada dentro de su línea, en **cuartos de casilla** (0, 4, 8…
  son casillas enteras; 2 es media casilla; los huecos se respetan). `width` y `height` son su
  tamaño en cuartos (solo se escriben si está estirada; 4 × 4 es una casilla; hasta 32 × 16), y `offset`,
  cuántos cuartos empieza por debajo de su línea (solo se escribe si no es 0).
  Una posición que pisaría otra entrada o pasa de 64 casillas se recoloca en el primer hueco libre
  de su fila, con un aviso al abrir. `layout.orientation` es `rows` (líneas = filas) o `columns`
  (líneas = columnas); `layout.spacing` es `full`, `half` o `quarter`.
- Los archivos de versiones anteriores (`schema_version` 1–4, donde `position` contaba casillas
  enteras) se convierten al abrirlos y se ven exactamente igual; junto a ellos queda una copia
  fechada del original (`<nombre>.json.schema4-…`).
- `stats_scope` es `independent` o `shared`; `autosave.mode` es `off`, `interval` o `per_press`.
- `per_key` conserva también entradas que ya no están configuradas. `history` guarda las últimas
  1000 sesiones y `taps` las últimas 1000 pruebas de tapping (los totales no tienen límite).
- `features` contiene las opciones de la 2.0 (ver [Configuración](#configuración)); un valor que
  falta o no es válido toma su valor predeterminado, como cualquier otro campo.
- `presets\settings.json` (global) guarda además `auto_switch`, `obs` (`enabled`, `port`),
  `universal_image` y `updates` (`never`, `ask`, `download`, `always`; no existe hasta la primera
  respuesta).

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
- **Formatos antiguos**: los archivos de los esquemas 1, 2 y 3 se leen sin pérdidas (esquemas 1
  y 2: todas sus entradas en una pestaña; esquema 3: las opciones de la 2.0 empiezan con sus
  valores predeterminados); antes de reescribirlos se guarda una copia exacta del original
  (`.schema1-<fecha>` / `.schema2-<fecha>` / `.schema3-<fecha>`). Si la carpeta de perfiles está vacía, un antiguo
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
- Sin telemetría, sin servicios, sin controladores. La única conexión a internet es la
  [comprobación de actualizaciones](#actualizaciones) en GitHub, y solo si la eliges (con
  *Desactivado (nunca preguntar)* nunca se conecta). La [salida para OBS](#obs-browser-source) es
  un servidor local en `127.0.0.1`, desactivado por defecto. Inicio automático solo si el usuario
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
- Si el proceso se termina a la fuerza, se pierden como mucho las pulsaciones de los últimos 30 s
  (con el autoguardado predeterminado; con *Después de cada pulsación*, como mucho las que
  esperaban a la escritura en curso).
- El **MP4** necesita Media Foundation de Windows (incluido en las ediciones normales; las
  ediciones *N* necesitan el *Media Feature Pack*). Los vídeos se reproducen sin sonido.
- Los sonidos `.ogg` deben ser Ogg **Vorbis**; otros códecs dentro de un `.ogg` (p. ej. Opus) solo
  funcionan si Windows tiene un decodificador para ellos. Un `.wav` funciona siempre.
- El cambio automático de perfil mira el programa en primer plano una vez por segundo, así que
  tarda 1–2 s en cambiar.

## Licencia

MIT — Copyright (c) 2026 Hailey_SS. Ver [`LICENSE`](../LICENSE).
