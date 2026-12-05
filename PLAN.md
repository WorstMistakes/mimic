# mimic: plan (v2)

## Objetivo
Overlay para OBS que muestre la tableta a su tamaño físico real, el área activa exacta y el lápiz en tiempo real. Personalizable con imágenes (foto de la tableta, cover IRL, etc.). Pensado para jugadores de osu! con drivers custom.

## Arquitectura
1. **Plugin de OpenTabletDriver (C#, .NET, OpenTabletDriver.Plugin 0.6.x)**
   - Elemento del pipeline que recibe cada reporte: posición cruda, presión, botones y si el lápiz está cerca.
   - Lee de la configuración de la tableta: ancho/alto físico en mm y resolución (MaxX/MaxY). Así cada modelo tiene su tamaño real automáticamente.
   - Lee el área activa del modo absoluto: ancho, alto, centro X/Y y rotación.
   - Envía todo por WebSocket local (por ejemplo ws://localhost:7373) a unos 60 a 120 Hz, con un mensaje aparte cuando cambia la tableta o el área.
   - Referencias: OTD-IPC de OpenKneeboard (hace algo parecido) y la documentación de plugins de Mrcubix.
2. **Overlay web (HTML + Canvas)** como Fuente de navegador en OBS
   - Dibuja la tableta a escala real, el área activa, el punto del lápiz, la estela y la presión.
   - Capas personalizables: imagen de fondo de la tableta (foto o cover), color/imagen del área, skin del cursor, opacidad, bordes, etc.
3. **Página de configuración** (local, la sirve el mismo plugin o una mini app)
   - Subir imágenes, ajustar colores y estilos, y previsualizar en vivo. Los perfiles se guardan en JSON.
4. **Soporte para otros drivers (fase 2)**
   - TabletDriverGUI (Hawku): leer su config.xml (área en mm) y las dimensiones de la tableta; la posición se toma del cursor en pantalla.
   - Wacom y drivers oficiales: área introducida a mano y posición desde el cursor.

## Fases
- F1: Plugin OTD mínimo que envía datos y overlay básico (tableta + área + punto).
- F2: Personalización con imágenes y página de configuración.
- F3: Extras: estela, presión, mapa de calor y estadísticas de uso del área.
- F4: Soporte para TabletDriverGUI y Wacom.

## Carpeta
D:\Proyectos\OsuObs\tablet-tracker (plugin/, overlay/, docs/)

---
## Actualización: driver del usuario = Devocub/TabletDriver (fork de hawku 0.1.5)
Revisado el código fuente:
- El área se guarda en `config/config.xml` (TabletArea en mm: ancho, alto, centro X/Y y rotación; también ScreenArea).
- El tamaño físico de cada tableta está en `config/wacom.cfg` / `tablet.cfg` (Width/Height en mm, MaxX/MaxY, MaxPressure), y el driver registra el nombre de la tableta en su log.
- No expone la posición del lápiz a otras apps: el servicio solo habla con su GUI por stdin/stdout y mueve el cursor con VMulti.

### Opciones
- **A (recomendada para empezar):** app externa que lee config.xml + .cfg (tamaño real y área exactos) y calcula la posición del lápiz invirtiendo el mapeo cursor → área. Es exacta mientras el lápiz está dentro del área. No hay presión ni hover. No toca el driver.
- **B (después):** fork del driver que envíe posición cruda, presión y hover por UDP/memoria compartida. Datos perfectos, pero hay que usar esa versión del driver.
- El plugin de OTD sigue en el plan para quienes usan OTD; el overlay es el mismo para todos los drivers.

## v0.2: contador de tosu + ayudante nativo (elegido el 5/12/2026)

Motivo: con el servidor en Python, el tracking a veces se traba y osu! pierde frametime. tosu ya corre, ya lee el juego y ya sirve overlays (también dentro del juego), pero no da la posición del cursor ni el área de la tableta. Entonces:

**mimic.exe (Rust, un solo archivo de pocos MB, con ícono en la bandeja)**
- Lee el área del driver: Devocub/hawku (config.xml) y OpenTabletDriver (settings.json), con la misma detección que hoy (procesos, historial de Windows, disco en segundo plano).
- Posición del lápiz: hilo propio que lee el cursor a 1000 Hz (Devocub) o recibe el UDP del plugin de OTD (7374), y la envía al overlay solo cuando cambia, hasta 240 veces por segundo.
- Servidor en 127.0.0.1:7373: `/events` (config + lápiz), Personalizar y su API (ajustes, imágenes, perfiles, detectar, examinar), y guardar/leer sesiones.
- Instala o actualiza el contador en la carpeta `static` de tosu.
- Nada de análisis ni de datos del juego: eso queda en el navegador.

**Overlay = contador de tosu (`static/mimic`)**
- `metadata.txt` para que aparezca en la lista de tosu y en su overlay in-game.
- Lee el juego directo de tosu (WebSocket v2 y precise): estado, mods, tiempo, hits, notas del mapa, fondo y skin.
- El análisis (zona usada, error de aim, panel de resultados) pasa de `analisis.py` a JavaScript.
- El lápiz y el área los toma de mimic.exe (`http://127.0.0.1:7373/events`).
- Al terminar una partida manda el resumen a mimic.exe para guardarlo en `sesiones`.

**Se mantiene:** el diseño, Personalizar, los perfiles, los datos en %APPDATA%\mimic y el plugin de OTD.

**Fases** (rama `v0.2-tosu`: las tres hechas y probadas con un tosu simulado; falta la prueba real)
1. mimic.exe en Rust con `/events`, ajustes, imágenes, perfiles y detección. El overlay actual ya funciona con eso (sin panel de partida). Prueba: tracking fluido y frametime.
2. Análisis y datos del juego en JS desde tosu. Vuelve el panel de resultados.
3. Contador instalado en tosu, instalador nuevo (sin Python) y README.

## Próximas versiones: mimic en Rust con Tauri

Hoy el backend es Python (unas 2.200 líneas) empaquetado con PyInstaller, y Personalizar se abre en una ventana de Edge en modo app. El overlay es una fuente de navegador de OBS y eso no cambia.

**Orden:** primero v0.1 probada por amigos y ajustada; después, en v0.2 o v0.3, pasar a Rust con Tauri. Esto reemplaza las ideas anteriores (pywebview o reescribir Personalizar a mano).

**Qué se reescribe en Rust:**
- Servidor HTTP + SSE en 127.0.0.1:7373 (por ejemplo axum) y receptor UDP del plugin de OTD (7374).
- Cliente WebSocket de tosu.
- Lectura de la config del driver (hawku/Devocub y OpenTabletDriver) y detección por procesos, historial de Windows y búsqueda en disco.
- Análisis de aim, sesiones y perfiles.
- Bandeja, autoarranque y aviso de primer inicio.

**Qué se reutiliza tal cual:** overlay/index.html, overlay/personalizar.html, i18n.js, fuentes, settings.default.json y el plugin de OTD (C#).

**Resultado esperado (estimado):** descarga de 4 a 6 MB (hoy 17 a 20), RAM del programa de 5 a 15 MB (hoy 40 a 60), arranque instantáneo, Personalizar como ventana nativa de mimic (WebView2) sin Edge visible.

**Costos:** varias sesiones de trabajo; Rust instalado en D: (RUSTUP_HOME y CARGO_HOME en D:, 1 a 2 GB); durante la transición, cada función nueva se hace dos veces, así que conviene congelar funciones mientras dura.

**Cómo hacerlo sin romper nada:** misma API y mismos archivos de datos (%APPDATA%\mimic, settings.json, perfiles, sesiones), para que el overlay y los usuarios no noten el cambio salvo en tamaño y velocidad. Validar con las mismas pruebas que hoy (overlay 200, Personalizar, segunda instancia, plugin UDP, tosu).
