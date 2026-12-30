// Catálogo de textos de la interfaz: `Identificador => "English", "Español";`.
// Marcadores: {0}, {1}… (mismos en todos los idiomas). Para añadir un idioma, añade una columna a
// cada entrada (y una variante a `Lang` y a la macro `catalog!`).
catalog! {
    // ---- Pestañas -------------------------------------------------------------------------
    TabDefaultName => "Tab {0}", "Pestaña {0}";

    // ---- Presets: carga, validación y guardado --------------------------------------------
    ErrFileMissing => "the file does not exist", "el archivo no existe";
    ErrDamaged => "damaged file: {0}", "archivo dañado: {0}";
    ErrNewerSchema => "created by a newer version of KPS Counter (schema_version {0}; this version supports up to {1})",
        "creado por una versión más reciente de KPS Counter (schema_version {0}; esta versión admite hasta {1})";
    ErrInvalidJson => "invalid JSON: {0}", "JSON inválido: {0}";
    ErrFileTooLarge => "the file is too large ({0} MB; the limit is {1} MB)", "el archivo es demasiado grande ({0} MB; el límite es {1} MB)";
    ErrNotJsonObject => "not a JSON object", "no es un objeto JSON";
    ErrNoSchema => "missing schema_version: not a KPS Counter preset", "falta schema_version: no es un preset de KPS Counter";
    ErrUnknownSchema => "unknown schema_version {0}", "schema_version {0} desconocida";
    ErrSchemaBackup => "could not keep a copy of the original file before upgrading it to schema {0} ({1}); it will not be opened, so it stays unchanged",
        "no se pudo guardar una copia del archivo original antes de actualizarlo al esquema {0} ({1}); no se abrirá para no modificarlo";
    ErrSetAsideDamaged => "the damaged file could not be set aside; it will not be opened so it is not overwritten",
        "no se pudo apartar el archivo dañado; no se abrirá para no sobrescribirlo";
    ErrSaveFailed => "Could not save {0}:\n{1}", "No se pudo guardar {0}:\n{1}";
    ErrSaverInternal => "Internal error while saving the profile. The next save will try again; the file on disk was not modified.",
        "Error interno al guardar el perfil. El próximo guardado lo volverá a intentar; el archivo del disco no se modificó.";
    ErrSaverRestarted => "Background saving stopped unexpectedly and has been restarted. The current state of the profile has been saved again.",
        "El guardado en segundo plano se detuvo de forma inesperada y se ha reiniciado. El estado actual del perfil se ha vuelto a guardar.";
    ErrSaverUnavailable => "Background saving is not available. The profile is saved directly when it closes and every 30 seconds (there may be a brief pause while saving); autosave after every press is paused.",
        "El guardado en segundo plano no está disponible. El perfil se guarda directamente al cerrarlo y cada 30 segundos (puede notarse una pausa breve al guardar); el autoguardado después de cada pulsación queda en pausa.";
    WarnNotObject => "“{0}” is not an object; default values are used", "«{0}» no es un objeto; se usan valores predeterminados";
    WarnInvalidField => "{0}.{1}: invalid value, the default is used", "{0}.{1}: valor inválido, se usa el predeterminado";
    WarnInvalidValue => "{0}: invalid value", "{0}: valor inválido";
    WarnInvalidKey => "configuration.keys: invalid key {0}", "configuration.keys: tecla inválida {0}";
    WarnInvalidInput => "configuration.inputs: invalid entry {0}", "configuration.inputs: entrada inválida {0}";
    WarnUnknownTab => "configuration.inputs: entry assigned to a tab that does not exist (moved to the first tab):",
        "configuration.inputs: entrada asignada a una pestaña que no existe (se pasa a la primera):";
    WarnDuplicateInput => "configuration.inputs: repeated entry ignored (an entry can only be in one tab): {0}",
        "configuration.inputs: entrada repetida ignorada (una entrada solo puede estar en una pestaña): {0}";
    WarnInputRelocated => "configuration.inputs: {0} did not fit in its cell (column repeated or beyond {1}) and was placed in the first free cell of its row",
        "configuration.inputs: {0} no cabía en su celda (columna repetida o mayor que {1}) y se colocó en la primera celda libre de su fila";
    WarnInvalidTab => "invalid tab skipped: {0}", "pestaña inválida omitida: {0}";
    WarnTooManyItems => "{0}: only the first {1} of {2} elements were read", "{0}: solo se leyeron los primeros {1} de {2} elementos";
    WarnInvalidPerKey => "memory.per_key: invalid entry {0}", "memory.per_key: entrada inválida {0}";
    WarnInvalidSession => "memory.history: invalid session skipped", "memory.history: sesión inválida omitida";
    WarnTotalFixed => "memory.total_presses ({0}) was lower than the sum per entry ({1}); corrected",
        "memory.total_presses ({0}) era menor que la suma por entrada ({1}); se corrige";
    WarnNoName => "missing name; the file name is used", "falta el nombre; se usa el del archivo";
    WarnRecoveredTemp => "the newer temporary copy was recovered (unexpected shutdown)", "se recuperó la copia temporal más reciente (cierre inesperado)";
    WarnMainUnreadableTemp => "the main file could not be read ({0}); the temporary copy was recovered",
        "el archivo principal no se pudo leer ({0}); se recuperó la copia temporal";
    WarnMainUnreadableBackup => "the main file could not be read ({0}); the backup copy was recovered",
        "el archivo principal no se pudo leer ({0}); se recuperó la copia de seguridad";
    LegacyPresetName => "Previous configuration", "Configuración anterior";

    // ---- Arranque y errores generales -----------------------------------------------------
    ErrInternal => "Internal error:\n{0}", "Error interno:\n{0}";
    ErrNoPresetsDir => "There is no presets folder with write permission:\n{0}", "No hay ninguna carpeta de presets con permiso de escritura:\n{0}";
    ErrNoAppData => "%APPDATA% is not defined", "%APPDATA% no está definido";
    ErrAutostartOpen => "Automatic start: “Latest Config” could not be opened ({0}):\n{1}", "Inicio automático: no se pudo abrir «Latest Config» ({0}):\n{1}";
    ErrStartup => "Could not start:\n{0}", "No se pudo iniciar:\n{0}";
    ErrImport => "Could not import {0}:\n{1}", "No se pudo importar {0}:\n{1}";
    ErrNotFound => "{0} was not found", "No se encontró {0}";
    ErrOpenPreset => "Could not open {0}:\n{1}", "No se pudo abrir {0}:\n{1}";
    ErrWin32 => "{0} failed (error {1})", "{0} falló (error {1})";
    ErrCaptureStart => "Keyboard and mouse capture could not be started:\n{0}", "No se pudo iniciar la captura de teclado y ratón:\n{0}";
    ErrCaptureInactive => "Keyboard capture is not active.", "La captura de teclado no está activa.";
    ErrAutosaveTimer => "The autosave timer could not be created; regular saving is kept.", "No se pudo crear el temporizador de autoguardado; se mantiene el guardado habitual.";
    ErrPrecisionTimer => "The 1 ms timer could not be created; decimal KPS is calculated when drawing.", "No se pudo crear el temporizador de 1 ms; el KPS con decimales se calcula al dibujar.";
    ErrClearBackup => "The backup copy could not be created; nothing was deleted:\n{0}", "No se pudo crear la copia de seguridad; no se ha borrado nada:\n{0}";
    ErrRegWrite => "could not write {0} (error {1})", "no se pudo escribir {0} (error {1})";
    ErrRegDelete => "could not delete {0} (error {1})", "no se pudo borrar {0} (error {1})";
    ErrExePath => "could not get the path of the executable", "no se pudo obtener la ruta del ejecutable";
    ErrNewInstance => "Could not open another instance:\n{0}", "No se pudo abrir otra instancia:\n{0}";
    ErrProfileLock => "“{0}” cannot be opened: KPS Counter could not make sure that no other instance is using this profile (Windows error {1}). To protect its statistics, it will not be opened.\nTry again; if the problem persists, restart Windows.",
        "No se puede abrir «{0}»: KPS Counter no pudo garantizar que ninguna otra instancia esté usando este perfil (error de Windows {1}). Para proteger sus estadísticas, no se abrirá.\nVuelve a intentarlo; si el problema continúa, reinicia Windows.";
    PresetInUse => "“{0}” is already open in another KPS Counter instance.\nLook for its icon in the system tray, or choose another profile.",
        "«{0}» ya está abierto en otra instancia de KPS Counter.\nBusca su icono en la bandeja del sistema o elige otro perfil.";
    TrayTip => "KPS Counter — {0}", "KPS Counter — {0}";

    // ---- Botones y diálogos genéricos -----------------------------------------------------
    Ok => "OK", "Aceptar";
    Cancel => "Cancel", "Cancelar";
    Yes => "yes", "sí";
    BtnYes => "&Yes", "&Sí";
    BtnNo => "&No", "&No";
    No => "no", "no";
    NameEmpty => "Type a name.", "Escribe un nombre.";

    // ---- Intervalo de autoguardado ----------------------------------------------------------
    IntervalZero => "the interval must be at least 1 ms", "el intervalo debe ser de al menos 1 ms";
    IntervalMax => "the interval cannot exceed {0} ms", "el intervalo no puede superar {0} ms";
    IntervalEnterNumber => "Type a number.", "Escribe un número.";
    IntervalOnlyDigits => "Type only a positive whole number (no signs or decimals).", "Escribe solo un número entero positivo (sin signos ni decimales).";
    IntervalTooBig => "The number is too large (maximum {0} ms).", "El número es demasiado grande (máximo {0} ms).";
    IntervalTitle => "Autosave interval", "Intervalo de autoguardado";
    IntervalLabel => "Save the statistics every:", "Guardar las estadísticas cada:";
    IntervalRange => "Minimum 1 ms · maximum {0} ({1} ms).", "Mínimo 1 ms · máximo {0} ({1} ms).";
    UnitMs => "milliseconds (ms)", "milisegundos (ms)";
    UnitS => "seconds (s)", "segundos (s)";
    UnitMin => "minutes (min)", "minutos (min)";

    // ---- Ventana principal -----------------------------------------------------------------
    BindPrompt => "Press a key… (Esc cancels)", "Pulsa una tecla… (Esc cancela)";
    HeaderMax => "MAX", "MÁX";
    HeaderSession => "SESSION", "SESIÓN";
    HeaderRecord => "MAX.", "MÁX.";
    HeaderTotal => "TOT.", "TOT.";
    NoEntries => "No entries · right-click › Entries", "Sin entradas · clic derecho › Entradas";
    StatusBinding => "Assigning key…", "Asignando tecla…";
    StatusInactive => "Capture inactive", "Captura inactiva";
    StatusArranging => "Arranging: drag, or stretch by an edge · Esc: finish", "Organizando: arrastra o estira por un borde · Esc: terminar";
    StatusActive => "Capture active (Raw Input)", "Captura activa (Raw Input)";
    DeviceKeyboard => "Keyboard", "Teclado";
    DeviceMouse => "Mouse", "Ratón";
    HintHide => "{0}: hide", "{0}: ocultar";
    HintUnavailable => "{0}: unavailable", "{0}: no disponible";
    MouseRoleLeft => "left", "izquierdo";
    MouseRoleRight => "right", "derecho";
    MouseRoleMiddle => "middle / wheel click", "central / rueda pulsada";
    MouseRoleSide1 => "side 1", "lateral 1";
    MouseRoleSide2 => "side 2", "lateral 2";
    MouseNone => "No mouse detected", "No se detecta ningún ratón";
    MouseOne => "Your mouse reports {0} buttons; Windows reports MB1–MB5", "Tu ratón declara {0} botones; Windows notifica MB1–MB5";
    MouseMany => "{0} mice ({1} buttons); Windows reports MB1–MB5", "{0} ratones ({1} botones); Windows notifica MB1–MB5";
    PrecisionPaused => "Calculation paused: the window is hidden", "Cálculo en pausa: la ventana está oculta";
    PrecisionCalc => "Calculation: {0} updates/s measured (target 1000 Hz)", "Cálculo: {0} actualizaciones/s medidas (objetivo 1000 Hz)";
    PrecisionDraw => "Drawing: {0} frames/s measured (only when the figure changes)", "Dibujo: {0} fotogramas/s medidos (solo cuando cambia la cifra)";
    PrecisionMeasuring => "Measuring rates…", "Midiendo frecuencias…";
    PrecisionMonitor => "Monitor: {0} · high-resolution timer: {1}", "Monitor: {0} · temporizador de alta resolución: {1}";
    RefreshUnknown => "unknown refresh rate", "refresco desconocido";
    SummaryTab => "Tab “{0}”: {1} presses · record {2} KPS", "Pestaña «{0}»: {1} pulsaciones · récord {2} KPS";
    SummaryDevices => "By device: keyboard {0} · mouse {1}", "Por dispositivo: teclado {0} · ratón {1}";
    SummaryHistory => "All-time: {0} presses · record {1} KPS", "Histórico: {0} pulsaciones · récord {1} KPS";
    SummarySessions => "Sessions: {0} · usage time: {1} h {2} min", "Sesiones: {0} · tiempo de uso: {1} h {2} min";
    SummaryFirstUse => "First use: {0} · this session: {1} presses", "Primer uso: {0} · esta sesión: {1} pulsaciones";

    // ---- Avisos y confirmaciones ------------------------------------------------------------
    PerPressWarning => "Autosave after every press\n\nStatistics will be written to disk after every press of a monitored entry, in order. If the disk cannot keep up, the presses that arrive during a write are grouped into the next one (each write contains the complete totals, so nothing is lost and memory use does not grow). This mode can considerably increase disk writes and CPU usage.\n\nKeyboard capture is not affected: writes happen on a separate thread.\n\nEnable it?",
        "Autoguardado después de cada pulsación\n\nLas estadísticas se guardarán en disco tras cada pulsación de una entrada supervisada, en orden. Si el disco no da abasto, las pulsaciones que llegan durante una escritura se agrupan en la siguiente (cada escritura contiene los totales completos, así que no se pierde nada y la memoria no crece). Esta modalidad puede incrementar considerablemente la escritura en disco y el uso de CPU.\n\nLa captura de teclado no se ve afectada: las escrituras se hacen en un hilo aparte.\n\n¿Activarla?";
    ClearMemoryConfirm => "Clear all the historical memory of “{0}”?\n\nThe accumulated presses, KPS records, sessions and history of this profile (all its tabs) will be reset to zero. Preferences and other profiles do not change.\n\nBefore clearing, a copy of the current file (“.cleared-<date>”) is saved in the presets folder.",
        "¿Borrar toda la memoria histórica de «{0}»?\n\nSe pondrán a cero las pulsaciones acumuladas, los récords de KPS, las sesiones y el historial de este perfil (todas sus pestañas). Las preferencias y los demás perfiles no cambian.\n\nAntes de borrarla se guarda una copia del archivo actual («.cleared-<fecha>») en la carpeta de presets.";
    AlreadyInList => "The key “{0}” is already in the list.", "La tecla «{0}» ya está en la lista.";
    AlreadyInTab => "“{0}” is already in the tab “{1}”. An entry can only be in one tab; use “Move to tab” to move it.",
        "«{0}» ya está en la pestaña «{1}». Una entrada solo puede estar en una pestaña; usa «Mover a pestaña» para moverla.";
    MaxEntries => "At most {0} entries are allowed.", "Se admiten como máximo {0} entradas.";
    HotkeyInvalid => "The shortcut must include Ctrl, Alt, Shift or Win, unless it is an F1–F24 key (so that game keys are not blocked).",
        "El atajo debe incluir Ctrl, Alt, Shift o Win, salvo que sea una tecla F1–F24 (para no bloquear teclas del juego).";
    HotkeyTaken => "The shortcut {0} is already used by another application.", "El atajo {0} ya lo usa otra aplicación.";
    HotkeyIsReset => "{0} is already the shortcut to reset the session.", "{0} ya es el atajo para reiniciar la sesión.";
    HotkeyIsHide => "{0} is already the show/hide shortcut.", "{0} ya es el atajo para mostrar/ocultar.";
    ClickThroughNotice => "The window will ignore mouse clicks.\nTo turn this off use the menu of the tray icon. Shortcut to hide/show: {0}.",
        "La ventana ignorará los clics del ratón.\nPara desactivarlo usa el menú del icono de la bandeja del sistema. Atajo para ocultar/mostrar: {0}.";
    AutostartDisabled => "KPS Counter will no longer start with Windows.\nOnly its automatic start entry was removed.",
        "KPS Counter ya no se iniciará con Windows.\nSe eliminó solo su entrada de inicio automático.";
    AutostartEnabled => "KPS Counter will start with Windows, hidden, with “Latest Config” (the last profile used).\n\nTo open it: the tray icon or the hide/show shortcut.\nYou can also enable or disable it in Task Manager → Startup apps.",
        "KPS Counter se iniciará con Windows en modo oculto con «Latest Config» (el último preset utilizado).\n\nPara abrirlo: icono de la bandeja del sistema o el atajo de ocultar/mostrar.\nTambién puedes activarlo o desactivarlo en Administrador de tareas → Aplicaciones de inicio.";
    AutostartReenabled => "\n\nIt was disabled in Task Manager; it has been enabled again because you turned it on here.",
        "\n\nEstaba deshabilitado en el Administrador de tareas; se ha vuelto a habilitar porque lo has activado aquí.";
    ErrAutostart => "Could not change the automatic start:\n{0}", "No se pudo cambiar el inicio automático:\n{0}";

    // ---- Pestañas ---------------------------------------------------------------------------
    TabNewTitle => "New tab", "Nueva pestaña";
    TabRenameTitle => "Rename tab", "Cambiar nombre de la pestaña";
    TabNameLabel => "Tab name:", "Nombre de la pestaña:";
    TabLimit => "At most {0} tabs are allowed.", "Se admiten como máximo {0} pestañas.";
    TabLastCannotDelete => "The only tab cannot be deleted. Create another tab first.", "No se puede eliminar la única pestaña. Crea otra pestaña antes.";
    TabDeleteEmptyConfirm => "Delete the tab “{0}”? It has no entries.", "¿Eliminar la pestaña «{0}»? No tiene entradas.";
    TabDeleteWithEntries => "The tab “{0}” contains entries ({1}). What should happen to them?\n\nYes: move them to the tab “{2}” (keeping their counts).\nNo: stop monitoring them (their counts are kept in the profile's memory).\nCancel: do not delete the tab.",
        "La pestaña «{0}» contiene entradas ({1}). ¿Qué hacer con ellas?\n\nSí: moverlas a la pestaña «{2}» (conservan sus conteos).\nNo: dejar de supervisarlas (sus conteos se conservan en la memoria del perfil).\nCancelar: no eliminar la pestaña.";

    // ---- Menú contextual --------------------------------------------------------------------
    MenuPreset => "Profile: {0}", "Perfil: {0}";
    MenuSwitchPreset => "Change profile…", "Cambiar de perfil…";
    MenuNewInstance => "Open another instance", "Abrir otra instancia";
    MenuHide => "Hide", "Ocultar";
    MenuShow => "Show", "Mostrar";
    MenuCancelBind => "Cancel key assignment", "Cancelar asignación de tecla";
    MenuAddKey => "Add key…", "Añadir tecla…";
    MenuAddKeyToTab => "Add key to “{0}”…", "Añadir tecla a «{0}»…";
    MenuAddMouseButton => "Add mouse button", "Añadir botón del ratón";
    MenuAddWheel => "Add mouse wheel", "Añadir rueda del ratón";
    MenuChangeKey => "Change key…", "Cambiar tecla…";
    MenuMoveToTab => "Move to tab", "Mover a pestaña";
    MenuRemove => "Remove", "Quitar";
    MenuOverallSettings => "Overall settings…", "Ajustes generales…";
    MenuEntries => "Entries", "Entradas";
    MenuTabs => "Tabs", "Pestañas";
    MenuTabNew => "New tab…", "Nueva pestaña…";
    MenuTabItem => "{0} ({1})", "{0} ({1})";
    MenuTabOpen => "Open", "Abrir";
    MenuTabRename => "Rename “{0}”…", "Cambiar nombre de «{0}»…";
    MenuTabRenameShort => "Rename…", "Cambiar nombre…";
    MenuTabLeft => "Move left", "Mover a la izquierda";
    MenuTabRight => "Move right", "Mover a la derecha";
    MenuTabDelete => "Delete “{0}”…", "Eliminar «{0}»…";
    MenuTabDeleteShort => "Delete…", "Eliminar…";
    MenuArrange => "Arrange by dragging", "Organizar arrastrando";
    MenuSpacingFull => "Full spacing", "Paso completo";
    MenuSpacingHalf => "1/2 spacing", "Paso de 1/2";
    MenuSpacingQuarter => "1/4 spacing", "Paso de 1/4";
    MenuFinishArranging => "Finish arranging", "Terminar de organizar";
    MenuNewLine => "Start a new line here", "Empezar una línea nueva aquí";
    MenuAddHere => "Add an input in this cell…", "Añadir una entrada en esta celda…";
    MenuRows => "Rows", "Filas";
    MenuColumns => "Columns", "Columnas";
    MenuOneLine => "All on one line", "Todo en una línea";
    MenuOnePerLine => "One per line", "Una por línea";
    MenuOrganize => "Layout", "Disposición";
    MenuCompact => "Compact", "Compacto";
    MenuBorderless => "Borderless", "Sin bordes";
    MenuTopmost => "Always on top", "Siempre visible";
    MenuTransparent => "Transparent background", "Fondo transparente";
    MenuClickThrough => "Ignore mouse clicks", "Ignorar clics del ratón";
    MenuOpacity => "Opacity", "Opacidad";
    MenuBgColor => "Background color…", "Color de fondo…";
    MenuTextColor => "Text color…", "Color del texto…";
    MenuAccentColor => "Accent color…", "Color de acento…";
    MenuAppearance => "Appearance", "Apariencia";
    MenuStatsIndependent => "Independent statistics per tab", "Estadísticas independientes por pestaña";
    MenuStatsShared => "Shared statistics (all tabs)", "Estadísticas compartidas (todas las pestañas)";
    MenuShowHistory => "Show record and total", "Mostrar récord y total";
    MenuShowSession => "Show session statistics", "Mostrar estadísticas de la sesión";
    MenuResetSession => "Reset session", "Reiniciar sesión";
    MenuClearMemory => "Clear historical memory…", "Borrar memoria histórica…";
    MenuStatistics => "Statistics", "Estadísticas";
    MenuHotkey => "Hide/show shortcut: {0}…", "Atajo ocultar/mostrar: {0}…";
    MenuHotkeyUnavailable => "Hide/show shortcut: {0} (unavailable)…", "Atajo ocultar/mostrar: {0} (no disponible)…";
    MenuDecimalsShow => "Show decimals", "Mostrar decimales";
    MenuDecimalsOne => "1 decimal ({0})", "1 decimal ({0})";
    MenuDecimalsN => "{0} decimals ({1})", "{0} decimales ({1})";
    MenuDecimals => "KPS precision", "Precisión del KPS";
    MenuAutosaveOff => "Only when closing and changing", "Solo al cerrar y al cambiar";
    MenuAutosaveInterval => "Every {0}…", "Cada {0}…";
    MenuAutosavePerPress => "After every press", "Después de cada pulsación";
    MenuAutosavePerPressNote => "(may increase disk writes)", "(puede aumentar la escritura en disco)";
    MenuAutosave => "Autosave", "Autoguardado";
    MenuAutostart => "Start with Windows (hidden)", "Iniciar con Windows (oculto)";
    MenuAutostartDisabled => "disabled in Task Manager", "deshabilitado en el Administrador de tareas";
    MenuAutostartOther => "registered for {0}", "registrado para {0}";
    MenuAlwaysHide => "Always hide", "Ocultar siempre";
    MenuWindowButtons => "Window buttons", "Botones de la ventana";
    MenuMinimizeHeader => "Minimize button:", "Botón Minimizar:";
    MenuMinimizeNormal => "Minimize to the taskbar", "Minimizar a la barra de tareas";
    MenuMinimizeHide => "Hide in the background", "Ocultar en segundo plano";
    MenuCloseHeader => "Close button (X):", "Botón Cerrar (X):";
    MenuCloseExit => "Close the application", "Cerrar la aplicación";
    MenuCloseHide => "Hide in the background", "Ocultar en segundo plano";
    MenuAskEachTime => "Ask each time", "Preguntar cada vez";
    AskMinimizeTitle => "What should Minimize do?", "¿Qué debe hacer Minimizar?";
    AskCloseTitle => "What should Close do?", "¿Qué debe hacer Cerrar?";
    AskContent => "You can change this later in Open Settings › General.", "Puedes cambiarlo después en Abrir configuración › General.";
    AskMinimizeNormal => "Minimize to the taskbar", "Minimizar a la barra de tareas";
    AskMinimizeNormalNote => "The window stays on the taskbar; click it there to restore it.", "La ventana queda en la barra de tareas; haz clic en ella para restaurarla.";
    AskCloseExit => "Close the application", "Cerrar la aplicación";
    AskCloseExitNote => "Saves the statistics and closes this instance.", "Guarda las estadísticas y cierra esta instancia.";
    AskHide => "Hide in the background", "Ocultar en segundo plano";
    AskHideNote => "Keeps counting without a window or taskbar button. Show it again with the tray icon or {0}.", "Sigue contando sin ventana ni botón en la barra de tareas. Vuelve a mostrarla con el icono de la bandeja o {0}.";
    AskHideNoteTrayOnly => "Keeps counting without a window or taskbar button. Show it again with the tray icon.", "Sigue contando sin ventana ni botón en la barra de tareas. Vuelve a mostrarla con el icono de la bandeja.";
    AskRemember => "&Remember my choice", "&Recordar mi elección";
    MenuResetConfig => "Reset preferences", "Restablecer preferencias";
    MenuExit => "Exit", "Salir";
    MenuOpenSettings => "Open Settings…", "Abrir configuración…";

    // ---- Ventana de entradas («Overall settings») -------------------------------------------
    EntTitle => "Entries: overall settings", "Entradas: ajustes generales";
    EntAdd => "Add", "Añadir";
    EntAddMouse => "Add mouse input", "Añadir entrada del ratón";
    EntSelected => "Selected entry", "Entrada seleccionada";
    EntTab => "Tab:", "Pestaña:";
    EntCount => "Entries: {0} of {1}", "Entradas: {0} de {1}";
    EntReset => "Reset entries (Z, X)…", "Restablecer entradas (Z, X)…";
    EntResetConfirm => "Remove every entry and go back to Z and X in a single tab? The counts of each key stay in the profile’s memory.", "¿Quitar todas las entradas y volver a Z y X en una sola pestaña? Los conteos de cada tecla se conservan en la memoria del perfil.";

    // ---- Ventana «Open Settings» -----------------------------------------------------------
    SetTitle => "Settings", "Configuración";
    SetPageProfile => "This profile", "Este perfil";
    SetPageColors => "Colors", "Colores";
    SetPageGeneral => "General", "General";
    SetProfileNote => "Saved in the profile “{0}”. Changes apply immediately.", "Se guarda en el perfil «{0}». Los cambios se aplican al momento.";
    SetColorsNote => "Saved in the profile “{0}”. Type each color in RGB (0–255) or in HEX (#RRGGBB): the other field updates at once.", "Se guarda en el perfil «{0}». Escribe cada color en RGB (0–255) o en HEX (#RRGGBB): el otro campo se actualiza al momento.";
    SetGeneralNote => "Saved for every profile and instance (settings.json). Changes apply immediately.", "Se guarda para todos los perfiles e instancias (settings.json). Los cambios se aplican al momento.";
    SetClose => "Close", "Cerrar";
    SetWindow => "Window", "Ventana";
    SetOpacity => "Opacity:", "Opacidad:";
    SetStatistics => "Statistics", "Estadísticas";
    SetScope => "Header:", "Cabecera:";
    SetShow => "Show:", "Mostrar:";
    SetShowHistory => "Record and total (all sessions)", "Récord y total (todas las sesiones)";
    SetShowSession => "This session only", "Solo esta sesión";
    SetDecimals => "Decimals:", "Decimales:";
    SetSaving => "Saving and shortcut", "Guardado y atajo";
    SetAutosave => "Autosave:", "Autoguardado:";
    SetAutosaveInterval => "At a fixed interval", "Con un intervalo fijo";
    SetInterval => "Interval: {0}…", "Intervalo: {0}…";
    SetHotkey => "Hide/show shortcut: {0}", "Atajo ocultar/mostrar: {0}";
    SetHotkeyUnavailable => "Hide/show shortcut: {0} (unavailable)", "Atajo ocultar/mostrar: {0} (no disponible)";
    SetHotkeyChange => "Change…", "Cambiar…";
    SetResetProfile => "Reset this profile’s preferences…", "Restablecer las preferencias del perfil…";
    SetResetConfirm => "Reset every preference of “{0}” to its default value? The inputs go back to Z and X in a single tab, and the window options and colors are reset. The statistics and the historical memory are kept.", "¿Restablecer todas las preferencias de «{0}» a su valor predeterminado? Las entradas vuelven a Z y X en una sola pestaña, y se restablecen las opciones de la ventana y los colores. Las estadísticas y la memoria histórica se conservan.";
    SetColorBackground => "Background", "Fondo";
    SetColorText => "Text", "Texto";
    SetColorAccent => "Accent", "Acento";
    SetColorDefault => "Default", "Por defecto";
    SetLanguage => "Language / Idioma:", "Idioma / Language:";
    SetAlwaysHide => "Always hide (Minimize and Close hide the window)", "Ocultar siempre (Minimizar y Cerrar ocultan la ventana)";
    SetUpdates => "Updates:", "Actualizaciones:";
    SetUpdatesNote => "New versions are looked for in the Releases of KPS Counter on GitHub.", "Las versiones nuevas se buscan en las Releases de KPS Counter en GitHub.";
    UpdNever => "Off (never ask)", "Desactivado (nunca preguntar)";
    UpdAsk => "Off (ask when there is a new version)", "Desactivado (preguntar si hay versión nueva)";
    UpdDownload => "On (download, ask before applying)", "Activado (descargar y preguntar antes de aplicar)";
    UpdAlways => "Always (download, apply and restart)", "Siempre (descargar, aplicar y reiniciar)";

    // ---- Funciones de la 2.0.0 en el overlay ---------------------------------------------
    MenuRenamePreset => "Rename profile…", "Renombrar perfil…";
    RenamePresetTitle => "Rename profile", "Renombrar perfil";
    RenamePresetLabel => "New name of the profile (its image folder is renamed too):", "Nuevo nombre del perfil (su carpeta de imágenes también cambia de nombre):";
    RenameAssetsError => "The profile was renamed, but its image folder (“{0}”) could not be renamed: {1}", "El perfil cambió de nombre, pero su carpeta de imágenes («{0}») no se pudo renombrar: {1}";
    MenuTapTest => "Tapping test…", "Prueba de tapping…";
    MenuTapCancel => "Close the tapping test", "Cerrar la prueba de tapping";
    MenuHistoryWindow => "History and charts…", "Historial y gráficas…";
    TapTitle => "Tapping test", "Prueba de tapping";
    TapDurationLabel => "Duration in seconds ({0}–{1}):", "Duración en segundos ({0}–{1}):";
    TapDurationInvalid => "Type a whole number of seconds from {0} to {1}.", "Escribe un número entero de segundos de {0} a {1}.";
    TapGetReady => "Get ready · {0} s test · every key of the profile counts", "Prepárate · prueba de {0} s · cuentan todas las teclas del perfil";
    TapGo => "GO!", "¡YA!";
    TapWaiting => "The time starts with your first press", "El tiempo empieza con tu primera pulsación";
    TapCancelHint => "Right-click → Close the tapping test to cancel", "Clic derecho → Cerrar la prueba de tapping para cancelar";
    TapRunning => "{0} presses · {1} KPS", "{0} pulsaciones · {1} KPS";
    TapAvg => "{0} KPS average", "{0} KPS de media";
    TapMaxBpm => "Max {0} KPS · ≈{1} BPM · {2} presses in {3} s", "Máx. {0} KPS · ≈{1} BPM · {2} pulsaciones en {3} s";
    TapConsistencyMs => "Consistency: ±{0} ms", "Consistencia: ±{0} ms";
    TapConsistencyUr => "Unstable rate: {0}", "Unstable rate: {0}";
    TapConsistencyBoth => "Consistency: ±{0} ms · UR {1}", "Consistencia: ±{0} ms · UR {1}";
    TapCloseHint => "Saved in the history · click to close", "Guardado en el historial · haz clic para cerrar";
    FxHands => "L {0}% · R {1}%", "Izq. {0}% · Der. {1}%";
    FxHandLeft => "Left", "Izquierda";
    FxHandRight => "Right", "Derecha";
    FxHandDefault => "Default ({0})", "Default ({0})";
    FxSoundError => "The record sound could not be loaded ({0}): {1}. Choose a .wav file or another .ogg.", "No se pudo cargar el sonido del récord ({0}): {1}. Elige un archivo .wav u otro .ogg.";
    FxObsError => "The OBS output could not start on port {0}: {1}. Choose another port in Settings → General.", "No se pudo iniciar la salida para OBS en el puerto {0}: {1}. Elige otro puerto en Configuración → General.";
    FxImageError => "Some images could not be opened:\n{0}", "No se pudieron abrir algunas imágenes:\n{0}";
    FxAutoError => "Automatic profile switch: “{0}” could not be opened ({1}).", "Cambio automático de perfil: no se pudo abrir «{0}» ({1}).";

    // ---- Ventana de historial ----------------------------------------------------------------
    HistTitle => "History — {0}", "Historial — {0}";
    HistGraph => "Chart:", "Gráfica:";
    HistRecord => "Record progression (per session)", "Evolución del récord (por sesión)";
    HistPerDay => "Presses per day", "Pulsaciones por día";
    HistTaps => "Tapping tests (average and max KPS)", "Pruebas de tapping (KPS medio y máximo)";
    HistExport => "Export CSV:", "Exportar CSV:";
    HistCsvSessions => "Sessions…", "Sesiones…";
    HistCsvKeys => "Totals per key…", "Totales por tecla…";
    HistCsvTaps => "Tapping…", "Tapping…";
    HistRecordSummary => "Record: {0} KPS · {1} sessions in the history (up to 1000)", "Récord: {0} KPS · {1} sesiones en el historial (hasta 1000)";
    HistPerDaySummary => "{0} days with presses · best day: {1} · total: {2}", "{0} días con pulsaciones · mejor día: {1} · total: {2}";
    HistTapsSummary => "{0} tests · best average: {1} KPS", "{0} pruebas · mejor media: {1} KPS";
    HistTapsLegend => "accent: average KPS · grey: max KPS", "acento: KPS medio · gris: KPS máximo";
    HistEmpty => "No data yet", "Todavía no hay datos";
    HistExported => "Saved:\n{0}", "Guardado:\n{0}";
    HistExportError => "Could not save {0}:\n{1}", "No se pudo guardar {0}:\n{1}";

    // ---- Open Settings: funciones de la 2.0.0 ---------------------------------------------
    SetPageFeatures => "Features", "Funciones";
    SetPageExtras => "Extras", "Extras";
    SetNone => "(none)", "(ninguno)";
    SetRemove => "Remove", "Quitar";
    SetChooseFile => "Choose…", "Elegir…";
    SetTapping => "Tapping test (start it from the right-click menu)", "Prueba de tapping (se inicia desde el menú del clic derecho)";
    SetBpmFactor => "BPM = KPS ×", "BPM = KPS ×";
    SetConsistency => "Consistency:", "Consistencia:";
    SetConsistencyMs => "Milliseconds (±ms)", "Milisegundos (±ms)";
    SetConsistencyUr => "Unstable rate (osu! style)", "Unstable rate (estilo osu!)";
    SetConsistencyBoth => "Both", "Las dos";
    SetTapHint => "15 = 1/4 streams", "15 = streams de 1/4";
    SetLive => "On the overlay", "En el overlay";
    SetGraph => "Live KPS graph (total KPS)", "Gráfica de KPS en vivo (KPS total)";
    SetGraphSeconds => "Last:", "Últimos:";
    SetHold => "Duration of the last press in each cell (long notes)", "Duración de la última pulsación en cada celda (long notes)";
    SetHands => "Left/right hand balance", "Balance mano izquierda/derecha";
    SetHandsEdit => "Hand of each key…", "Mano de cada tecla…";
    SetHeat => "Heatmap (live KPS)", "Mapa de calor (KPS en vivo)";
    SetHeatKeys => "Number of each key", "Número de cada tecla";
    SetHeatBig => "Big number (total KPS)", "Cifra grande (KPS total)";
    SetHeatFps => "Transition:", "Transición:";
    SetHeatLevels => "Colors and levels…", "Colores y niveles…";
    SetHeatNote => "The heatmap redraws the overlay several times per second while it is on, so it uses a little extra CPU. It never paints over the background image; it tints the image of each cell.", "El mapa de calor redibuja el overlay varias veces por segundo mientras está activo, así que usa algo más de CPU. Nunca pinta sobre la imagen de fondo; sí tiñe la imagen de cada celda.";
    SetAlert => "When the record is beaten", "Al superar el récord";
    SetAlertFlash => "Flash", "Destello";
    SetAlertSound => "Sound", "Sonido";
    SetAlertPick => "Sound file…", "Archivo de sonido…";
    SetAlertTest => "Play", "Probar";
    SetAlertNoFile => "No sound file chosen (.wav or .ogg).", "No se ha elegido ningún sonido (.wav u .ogg).";
    SetSoundFiles => "Sounds", "Sonidos";
    SetResetHotkey => "Shortcut to reset the session (optional)", "Atajo para reiniciar la sesión (opcional)";
    SetAuto => "Automatic profile switch", "Cambio automático de perfil";
    SetAutoExe => "Program for this profile:", "Programa de este perfil:";
    SetAutoNote => "E.g. osu!.exe. Turn it on in General.", "P. ej. osu!.exe. Se activa en General.";
    SetImages => "Image or video (PNG, JPG, GIF, MP4)", "Imagen o vídeo (PNG, JPG, GIF, MP4)";
    SetImgBackground => "Background image", "Imagen de fondo";
    SetImgCells => "Image of each key", "Imagen de cada tecla";
    SetImgCellsEdit => "Choose the image of each key…", "Elegir la imagen de cada tecla…";
    SetImgStatus => "Background of this profile: {0} · keys with an image: {1} of {2}. The files are copied to presets\\assets-for-presets.", "Fondo de este perfil: {0} · teclas con imagen: {1} de {2}. Los archivos se copian a presets\\assets-for-presets.";
    SetImageFiles => "Images and videos", "Imágenes y vídeos";
    SetVideoWarning => "A video (MP4) is decoded continuously while it is shown, which can increase GPU and CPU use. PNG is recommended for a still image.\n\nUse this video anyway?", "Un vídeo (MP4) se decodifica de forma continua mientras se muestra, lo que puede aumentar el uso de GPU y CPU. Para una imagen fija se recomienda PNG.\n\n¿Usar este vídeo de todos modos?";
    SetImportError => "Could not copy {0}:\n{1}", "No se pudo copiar {0}:\n{1}";
    SetTheme => "Theme:", "Tema:";
    SetThemeApply => "Apply theme", "Aplicar tema";
    SetThemeNote => "A theme sets the three colors and the heatmap colors. Everything stays editable.", "Un tema cambia los tres colores y los del mapa de calor. Todo sigue siendo editable.";
    ThemeDefault => "Default", "Predeterminado";
    ThemeMidnight => "Midnight", "Medianoche";
    ThemeForest => "Forest", "Bosque";
    ThemeSunset => "Sunset", "Atardecer";
    ThemeMono => "Monochrome", "Monocromo";
    ThemeLight => "Light", "Claro";
    SetGlobalFeatures => "For every profile", "Para todos los perfiles";
    SetAutoSwitch => "Switch profile automatically by the program in the foreground", "Cambiar de perfil automáticamente según el programa en primer plano";
    SetObs => "OBS output (Browser Source)", "Salida para OBS (Browser Source)";
    SetObsPort => "Port:", "Puerto:";
    SetObsPortInvalid => "The port must be a number from {0} to 65535.", "El puerto debe ser un número de {0} a 65535.";
    SetUniversal => "Universal image", "Imagen universal";
    SetHandsTitle => "Hand of each key", "Mano de cada tecla";
    SetHandsNote => "Choose the hand of each key. “Default” splits each row in two halves (left half → left hand); mouse buttons count as the right hand.", "Elige la mano de cada tecla. «Default» divide cada fila en dos mitades (mitad izquierda → mano izquierda); los botones del ratón cuentan como mano derecha.";
    SetHandsHand => "Hand:", "Mano:";
    SetLevelsTitle => "Heatmap colors", "Colores del mapa de calor";
    SetLevelsNote => "Each level gives the color at that KPS; between levels the color blends smoothly. From 2 to 8 levels.", "Cada nivel da el color a ese KPS; entre niveles el color se mezcla de forma suave. De 2 a 8 niveles.";
    SetLevelAdd => "Add level", "Añadir nivel";
    SetLevelRemove => "Remove level", "Quitar nivel";
    SetLevelDefaults => "Default levels", "Niveles predeterminados";
    SetCellsTitle => "Image of each key", "Imagen de cada tecla";
    SetCellsNote => "Choose a key and its image (PNG recommended). The image fills the cell; the heatmap tints it and a pressed key is highlighted with the accent color.", "Elige una tecla y su imagen (se recomienda PNG). La imagen llena la celda; el mapa de calor la tiñe y una tecla pulsada se resalta con el color de acento.";

    UpdFirstTitle => "Updates", "Actualizaciones";
    UpdFirstHeading => "How do you want to get new versions of KPS Counter?", "¿Cómo quieres recibir las versiones nuevas de KPS Counter?";
    UpdFirstNote => "New versions are looked for in the Releases of KPS Counter on GitHub. Click an option and close this window; you can change it later in Settings → General.", "Las versiones nuevas se buscan en las Releases de KPS Counter en GitHub. Haz clic en una opción y cierra esta ventana; se puede cambiar después en Configuración → General.";
    UpdAvailable => "KPS Counter {0} is available (you have {1}).\n\nUpdate now? A copy of the current version is kept as KPS-Counter.exe.bak and the program restarts.", "Está disponible KPS Counter {0} (tienes la {1}).\n\n¿Actualizar ahora? Se guarda una copia de la versión actual como KPS-Counter.exe.bak y el programa se reinicia.";
    UpdDownloaded => "KPS Counter {0} has been downloaded and verified (you have {1}).\n\nApply it now? A copy of the current version is kept as KPS-Counter.exe.bak and the program restarts.", "Se ha descargado y verificado KPS Counter {0} (tienes la {1}).\n\n¿Aplicarla ahora? Se guarda una copia de la versión actual como KPS-Counter.exe.bak y el programa se reinicia.";
    UpdFailed => "The update to {0} failed: {1}\n\nThe current version keeps working. Details: {2}", "La actualización a la {0} falló: {1}\n\nLa versión actual sigue funcionando. Detalles: {2}";

    // ---- Selector de perfiles ---------------------------------------------------------------
    SelNever => "never", "nunca";
    SelErrCreate => "The profile selector could not be created.", "No se pudo crear el selector de presets.";
    SelTitle => "Select configuration", "Seleccionar configuración";
    SelHeading => "Choose a configuration to start", "Elige una configuración para empezar";
    SelGroupNew => "A · New Config — new profile: keys Z and X, statistics at zero", "A · New Config — preset nuevo: teclas Z y X, estadísticas a cero";
    SelName => "Name:", "Nombre:";
    SelCreate => "Create and open", "Crear y abrir";
    SelGroupLatest => "B · Latest Config — last configuration used", "B · Latest Config — última configuración utilizada";
    SelGroupCustom => "C · Custom Config — all the profiles in the folder", "C · Custom Config — todos los presets de la carpeta";
    SelSearch => "Search:", "Buscar:";
    SelOpenFolder => "Open folder", "Abrir carpeta";
    SelOpenSelected => "Open selected", "Abrir seleccionado";
    SelNameCue => "Name of the new profile", "Nombre del nuevo preset";
    SelSearchCue => "Type part of the name (case-insensitive)", "Escribe parte del nombre (sin distinguir mayúsculas)";
    SelColName => "Name", "Nombre";
    SelColPresses => "Presses", "Pulsaciones";
    SelColRecord => "KPS record", "Récord KPS";
    SelColEntries => "Entries", "Entradas";
    SelColLastUsed => "Last used", "Último uso";
    SelRecovered => " (recovered)", " (recuperado)";
    SelOpenHere => " (open here)", " (abierto aquí)";
    SelInUse => " (in use — unavailable)", " (en uso — no disponible)";
    SelLatestButton => "Open “{0}”  ·  last used {1}  ·  {2} presses", "Abrir «{0}»  ·  último uso {1}  ·  {2} pulsaciones";
    SelLatestInUse => "“{0}” is open in another instance (unavailable)", "«{0}» está abierto en otra instancia (no disponible)";
    SelNoLatest => "No configuration has been used yet", "Todavía no se ha utilizado ninguna configuración";
    SelCount => "{0} of {1} profiles", "{0} de {1} presets";
    SelIgnored => " · {0} ignored (see)", " · {0} ignorados (ver)";
    SelIgnoredDetail => ".json files in the folder that cannot be opened (they are not modified):\n\n{0}", "Archivos .json de la carpeta que no se pueden abrir (no se modifican):\n\n{0}";
    SelNeedName => "Type a name for the new profile.", "Escribe un nombre para el nuevo preset.";
    SelNameTaken => "A profile named “{0}” already exists. Choose another name.", "Ya existe un preset llamado «{0}». Elige otro nombre.";
    SelErrCreatePreset => "The profile could not be created:\n{0}", "No se pudo crear el preset:\n{0}";
    SelPickOne => "Select a profile from the list.", "Selecciona un preset de la lista.";
    SelOpenedWithFixes => "“{0}” was opened with corrections:\n\n• {1}", "«{0}» se abrió con correcciones:\n\n• {1}";
    SelMoreWarnings => "\n• … and {0} more", "\n• … y {0} más";
}