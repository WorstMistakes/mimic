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

## Próximas versiones: app de escritorio propia

Hoy Personalizar es una página web que mimic abre en una ventana propia con el motor de Edge (modo app). El overlay sigue siendo una fuente de navegador de OBS.

- **Paso 1 (v0.2):** ventana embebida con WebView2 (por ejemplo pywebview), con su propio proceso, ícono y barra de título de mimic, sin depender del ejecutable de Edge.
- **Paso 2 (más adelante):** app de escritorio escrita desde cero (por ejemplo C# con WinUI/WPF, o Tauri), con nuestras propias reglas de interfaz y componentes: bandeja, Personalizar y vista previa en un solo programa.
- Esto suma trabajo y peso, así que conviene hacerlo cuando el formato de estilos y perfiles esté estable, para no reescribir dos veces.
