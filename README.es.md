<p align="center">
  <img src="icon/KPS-Icon.png" width="128" alt="Icono de KPS Counter">
</p>

<h1 align="center">⌨️ KPS Counter</h1>

<p align="center">
  Un contador de pulsaciones por segundo para osu!mania y juegos de ritmo. Un solo <code>.exe</code>, sin instalación.
</p>

<p align="center">
  <a href="README.md">English</a> • <b>Español</b>
</p>

<p align="center">
  <img src="docs/screenshots/main-es.png" width="620" alt="KPS Counter contando un stream de 4K a 15,00 KPS">
</p>

KPS Counter muestra en directo lo rápido que pulsas tus teclas mientras juegas.

Cuenta cada tecla (y botón del ratón) que le indiques, enseña tu KPS actual, tu récord y tus
pulsaciones totales, y lo recuerda todo entre sesiones.

Es un único `KPS-Counter.exe` para Windows. No hay que instalar nada: lo descargas, lo abres,
eliges tus teclas y a jugar.

> [!NOTE]
> KPS Counter necesita **Windows 10 u 11 de 64 bits**. No funciona en Windows 7/8 ni en sistemas
> de 32 bits.

---

## Qué hace

- 🎯 cuenta las pulsaciones por segundo con una **ventana exacta de 1 segundo**, no con una media aproximada
- 🔢 muestra tu KPS actual con hasta 3 decimales, recalculado 1000 veces por segundo
- 🏆 guarda tu récord y tus pulsaciones totales, en general y por tecla
- 🖱️ también cuenta los botones del ratón (MB1–MB5) y la rueda
- 🎮 sigue contando con el juego en primer plano, sin hooks y sin inyectar nada en el juego
- 🔁 ignora la auto-repetición de Windows: mantener una tecla cuenta una sola vez
- 🧩 te deja colocar las teclas en una cuadrícula igual a tu distribución real
- 🗂️ admite pestañas y varias ventanas a la vez, cada una con su perfil
- 🪟 puede quedarse encima del juego: sin bordes, con fondo transparente y dejando pasar los clics
- 💾 guarda todo en perfiles junto al `.exe`, así que puedes llevarlo en un USB
- 🥁 prueba de tapping con KPS medio y máximo, BPM y consistencia (ms o UR estilo osu!)
- 📈 gráfica de KPS en vivo, duración de las long notes, balance de manos y mapa de calor
- 🖼️ imagen de fondo y de cada tecla: PNG, JPG, GIF animado o MP4
- 🔔 aviso de récord con un destello o tu propio sonido, y atajo para reiniciar la sesión
- 🎥 salida para OBS (Browser Source) y cambio automático de perfil para cada juego
- 📊 ventana de historial con gráficas y exportación a CSV
- 🌐 interfaz en inglés y español

---

## 🚀 Cómo empezar

### 1. Descárgalo

⬇️ **[Descarga el último KPS-Counter.exe](https://github.com/haiscs/KPS-Counter/releases/latest)**

No necesitas Rust, ni el Visual C++ Redistributable, ni permisos de administrador.

### 2. Ponlo en una carpeta

Crea una carpeta para él y mete el `.exe` dentro. Tus perfiles se guardarán en una carpeta
`presets` justo al lado.

### 3. Ábrelo

Haz doble clic en `KPS-Counter.exe`.

El `.exe` no está firmado, así que Windows SmartScreen puede avisarte la primera vez. Pulsa
**Más información** y después **Ejecutar de todas formas**.

### 4. Elige un perfil

Cada vez que se abre puedes elegir: crear un perfil nuevo, volver a abrir el último o escoger
cualquiera de la lista.

<p align="center">
  <img src="docs/screenshots/selector-es.png" width="520" alt="Selector de perfiles">
</p>

### 5. Añade tus teclas

La interfaz empieza en inglés; para ponerla en español: clic derecho → **Open Settings…** → **General** → **Language / Idioma** → **Español**.

Clic derecho en la ventana → **Entradas** → **Añadir tecla…** y pulsa la tecla con la que juegas.
Repite con cada tecla. Los botones del ratón y la rueda están en el mismo menú.

**Entradas** → **Ajustes generales…** abre una ventana con la lista completa, para añadir, cambiar,
mover o quitar cualquiera de ellas.

<p align="center">
  <img src="docs/screenshots/entries-es.png" width="460" alt="Ventana de entradas con la lista de teclas">
</p>

Listo. Ponte a jugar y mira cómo sube el número.

---

## 🧩 Tu distribución, a tu manera

<p align="center">
  <img src="docs/screenshots/grid-tabs-es.png" width="620" alt="Distribución de 7K con un hueco, teclas del teclado numérico y pestañas">
</p>

Clic derecho → **Disposición** → **Organizar arrastrando**, y arrastra las teclas adonde quieras.

- cada tecla guarda su fila y su columna, y **los huecos se quedan donde los dejes**
- si sueltas una tecla sobre otra, se intercambian; nada más se mueve
- coloca teclas a **media casilla o a un cuarto** (*Paso completo* / *de 1/2* / *de 1/4*) y
  **estíralas** arrastrando cualquiera de sus cuatro bordes (1, 1½, 1¾ teclas…)
- si una tecla estorba, pasa a la fila o columna siguiente, y ves adónde irá antes de soltar

<p align="center">
  <img src="docs/screenshots/arrange-es.png" width="620" alt="Al estirar la E hacia la izquierda, la W, que estorba, pasa a un hueco de abajo">
</p>

<p align="center">
  <img src="docs/screenshots/layout-es.png" width="620" alt="Teclas desplazadas media casilla, con Shift y Espacio estiradas">
</p>
- mientras organizas, haz clic derecho en una celda vacía para añadir una tecla justo ahí
- usa filas o columnas y reparte tus teclas en **pestañas** (por ejemplo *Teclas* y *Ratón*)

---

## 📊 Estadísticas y perfiles

Cada perfil recuerda su propio historial: pulsaciones totales por tecla, tu récord de KPS (con
fecha), sesiones y tiempo de juego. Puedes ver el **récord y el total** o solo la **sesión actual**.

Los perfiles son archivos JSON normales en `presets\config\`. Se guardan de forma segura (primero
un archivo temporal y una copia de seguridad), así que un cierre inesperado o un corte de luz no
borran tus estadísticas.

Puedes abrir **varias instancias** a la vez, cada una con su perfil, y todas cuentan al mismo
tiempo.

Abre **Estadísticas › Historial y gráficas…** para ver cómo sube tu récord sesión a sesión, tus
pulsaciones por día y tus pruebas de tapping, y exportarlo todo a CSV.

<p align="center">
  <img src="docs/screenshots/history-es.png" width="560" alt="Ventana de historial: evolución del récord de 6 a 17 KPS">
</p>

---

## 📈 Más que un número

Activa lo que necesites en **Abrir configuración › Funciones**:

- una **gráfica de KPS en vivo** de los últimos 10–30 segundos
- la **duración** de tu última pulsación en cada tecla, ideal para las long notes
- tu **balance entre mano izquierda y derecha**
- un **mapa de calor** que calienta los números a medida que aceleras, con tus colores y niveles

<p align="center">
  <img src="docs/screenshots/features-es.png" width="620" alt="Gráfica en vivo, mapa de calor, duración de la pulsación y balance de manos en un stream a 12 KPS">
</p>

---

## 🥁 Prueba de tapping

Clic derecho › **Prueba de tapping…**, elige cuánto dura (1–300 s) y adelante: una cuenta atrás de
3 segundos, y el tiempo empieza con tu primera pulsación. Obtienes tu KPS medio y máximo, los BPM
y tu consistencia (en ms y/o UR estilo osu!). Cada resultado se guarda, así puedes ver cómo
mejoras.

<p align="center">
  <img src="docs/screenshots/tapping-es.png" width="620" alt="Resultado de la prueba de tapping: 10,30 KPS de media, 154,5 BPM, UR 106">
</p>

---

## 🪟 Opciones de la ventana

- siempre visible, sin bordes, fondo transparente, opacidad y tus propios colores
- ignorar clics, para que la ventana nunca te robe un clic
- atajo global **`Ctrl+Shift+K`** para ocultarla o mostrarla
- iniciar con Windows oculto en la bandeja, listo cuando abras el juego
- **Ocultar siempre** (activado por defecto): los botones Minimizar y Cerrar solo ocultan la
  ventana para que no la cierres sin querer; para cerrarla de verdad, **Salir** en el menú

<p align="center">
  <img src="docs/screenshots/menu-es.png" width="230" alt="Menú del clic derecho">
</p>

---

## ⚙️ Configuración

Todo está en una sola ventana, **Abrir configuración…**, con cinco páginas: *Este perfil*,
*Funciones*, *Extras* (imágenes y vídeo, aviso de récord, atajo de reinicio), *Colores* (con
temas) y *General* (idioma, actualizaciones, salida para OBS, cambio automático de perfil). Los
cambios se aplican al momento, sin botón *Aceptar*.

<p align="center">
  <img src="docs/screenshots/settings-es.png" width="520" alt="Ventana de configuración, página Funciones">
</p>

---

## 🔒 ¿Es un keylogger?

No.

- Solo cuenta las teclas que añades. Cualquier otra tecla se descarta al instante y nunca se guarda.
- Nunca guarda lo que escribiste ni en qué orden, solo **contadores**: totales por tecla, récords
  y duración de las sesiones.
- Del ratón solo lee los botones y la rueda, nunca dónde está el cursor.
- Sin telemetría, sin servicios ni controladores. La única conexión a internet es la
  comprobación opcional de actualizaciones en GitHub (la eliges la primera vez; *Desactivado
  (nunca preguntar)* no se conecta nunca). La salida para OBS es un servidor local en
  `127.0.0.1`, desactivado por defecto. Siempre muestra una ventana o un icono en la bandeja, y es
  un proceso normal en el Administrador de tareas.

---

## ⚠️ A tener en cuenta

- **Juegos ejecutados como administrador:** Windows no pasa su entrada a programas normales.
  Ejecuta también KPS Counter como administrador o no contará mientras ese juego tenga el foco.
- **Pantalla completa exclusiva:** la ventana no se puede dibujar encima de un juego en pantalla
  completa exclusiva (pero sigue contando). Usa el modo sin bordes o en ventana (osu! lo tiene),
  un segundo monitor u OBS.
- **Botones del ratón 6 en adelante:** Windows solo informa de los botones 1–5. Los botones extra
  funcionan si el software de tu ratón los asigna a una tecla.

---

## 📚 Documentación

- **[Guía de usuario](docs/USER_GUIDE.es.md)** ([in English](docs/USER_GUIDE.md)): cada opción del
  menú, pestañas, instancias, autoguardado, el formato de los perfiles y las limitaciones conocidas.
- **[Arquitectura](docs/ARCHITECTURE.md)**: cómo está hecho y por qué (en inglés).
- **[Rendimiento](docs/PERFORMANCE.md)**: mediciones de CPU, memoria y disco (en inglés).
- **[Pruebas](docs/TESTING.md)**: qué cubren las pruebas automáticas y cómo ejecutarlas (en inglés).
- **[Registro de cambios](CHANGELOG.md)**: qué cambió en cada versión (en inglés).

---

## 🧑‍💻 Compilar desde el código

Necesitas Windows 10/11 x64, [Rust](https://rustup.rs) (estable, 1.77 o posterior) y
**Visual Studio Build Tools 2022** con la carga de trabajo *Desarrollo para el escritorio con C++*.

```powershell
winget install Rustlang.Rustup
```

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

```powershell
git clone https://github.com/haiscs/KPS-Counter.git
cd KPS-Counter
cargo build --release --target x86_64-pc-windows-msvc
```

El `.exe` queda en `target\x86_64-pc-windows-msvc\release\KPS-Counter.exe`.

Para ejecutar las pruebas (el motor está en el crate `kps-core` del mismo espacio de trabajo):

```powershell
cargo test --workspace --release --target x86_64-pc-windows-msvc
```

---

## 📜 Licencia

KPS Counter se publica con la [licencia MIT](LICENSE). Las bibliotecas incluidas en el `.exe` y
sus licencias están en [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Hecho por **Hailey_SS** ([@haiscs](https://github.com/haiscs)), con la ayuda de Claude (asistente
de IA de Anthropic) en el código, las pruebas y la documentación.
