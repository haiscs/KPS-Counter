# KPS Counter

**Español** · [English](README.en.md)

Contador de **pulsaciones por segundo (KPS)** para Windows 10/11 x64, pensado para osu!,
osu!mania y juegos de ritmo. Un único `KPS-Counter.exe` de ~1,3 MB, portátil, sin instalación,
escrito en Rust sobre la API Win32 (Raw Input + GDI).

Creado por **Hailey_SS** ([@haiscs](https://github.com/haiscs)). Licencia MIT.

## Descarga

Descarga `KPS-Counter.exe` desde [Releases](https://github.com/haiscs/KPS-Counter/releases) y
ejecútalo desde cualquier carpeta. Los perfiles se guardan en `presets\` junto al `.exe`. No
necesita permisos de administrador, Rust ni el Visual C++ Redistributable.

## Funciones

- KPS total y por tecla con **ventana deslizante exacta de 1 s**, récords y totales; decimales
  opcionales recalculados a 1000 Hz.
- Captura global con **Raw Input** (cuenta con el juego en primer plano), sin hooks ni inyección;
  ignora la auto-repetición de Windows.
- **Teclado y ratón**: cualquier tecla, botones MB1–MB5 y la rueda.
- **Perfiles JSON** con memoria histórica propia, guardado atómico y recuperación ante fallos.
- **Cuadrícula con posiciones fijas** (arrastrar y soltar, huecos respetados), **pestañas** y
  **varias instancias** a la vez.
- Overlay siempre visible, sin bordes, fondo transparente, opacidad, click-through, colores y
  atajo global `Ctrl+Shift+K` para ocultar/mostrar.
- Inicio con Windows en modo oculto, autoguardado configurable, interfaz en inglés o español.
- Sin red ni telemetría: no es un keylogger (solo cuenta las entradas que eliges).

Uso, menús, formato de los perfiles, arquitectura y limitaciones: **[manual completo](docs/MANUAL.md)**.

## Compilar

Requisitos: Windows 10/11 x64, [Rust](https://rustup.rs) estable (1.77 o posterior) con el
toolchain `stable-x86_64-pc-windows-msvc` y **Visual Studio Build Tools 2022** con la carga de
trabajo *Desarrollo para el escritorio con C++*.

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

Pruebas y comprobaciones:

```powershell
cargo test --release --target x86_64-pc-windows-msvc
```

```powershell
cargo clippy --target x86_64-pc-windows-msvc --all-targets -- -D warnings
```

```powershell
cargo fmt --check
```

Las pruebas con Raw Input real están marcadas `#[ignore]` porque inyectan teclas (F22–F24) y
necesitan un escritorio interactivo; se ejecutan añadiendo `-- --include-ignored`.

## Estructura

```
├── Cargo.toml, Cargo.lock   Manifiesto y versiones exactas de las dependencias
├── build.rs                 Incrusta el manifiesto, el icono y la información de versión
├── .cargo/config.toml       Enlace estático del CRT (+crt-static)
├── .github/workflows/       Integración continua (formato, clippy, pruebas, compilación)
├── res/                     Manifiesto de Windows
├── icon/                    KPS-Icon.ico (incrustado) y KPS-Icon.png (original 512×512)
├── src/                     Código fuente (lógica sin Win32 + captura, ventana y dibujo)
├── tests/                   Pruebas de integración (flujo, Raw Input real, varias instancias)
├── examples/                Generador de carga para mediciones
└── docs/MANUAL.md           Manual completo
```

## Autoría

- **Autora y creadora:** Hailey_SS — [@haiscs](https://github.com/haiscs).
- **Colaborador:** Claude (asistente de IA de Anthropic), en la implementación, las pruebas y la
  documentación bajo la dirección de Hailey_SS.

Las dependencias (`windows-sys` de Microsoft y `serde_json`, ambas MIT OR Apache-2.0) y Rust
conservan su autoría y licencias propias. Licencia del proyecto: [MIT](LICENSE),
Copyright (c) 2026 Hailey_SS.
