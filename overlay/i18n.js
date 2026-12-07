// mimic · idiomas (español / English)
// El texto de la app está escrito en español; acá está su traducción al inglés.
// Idioma: el que elijas en Personalizar (style.idioma), o el del sistema si está en "auto".
(function () {
  const EN = {
    // ---- Personalizar: estructura
    'Personalizar': 'Customize', 'Deshacer cambios': 'Undo changes', 'Guardar': 'Save', 'Estilo rápido': 'Quick style', 'Secciones': 'Sections',
    'Restaurar todo': 'Reset everything', 'Vista previa en vivo': 'Live preview', 'Vista previa de resultados': 'Preview results',
    'Volver a la vista normal': 'Back to normal view', 'Ver como en Twitch': 'View as on Twitch', 'Enviar a OBS:': 'Send to OBS:',
    'Juntos (1 fuente)': 'Together (1 source)', 'Separados (una fuente por parte)': 'Separate (one source per part)',
    'Pantalla completa · esquina (640 × 360)': 'Fullscreen game · corner (640 × 360)',
    'Juego 1280×720 · columna al lado (620 × 1060)': '1280×720 game · side column (620 × 1060)',
    'Juego 1280×720 · barra abajo (1280 × 340)': '1280×720 game · bottom bar (1280 × 340)',
    'Tamaño personalizado': 'Custom size', 'Acomodo libre · arrastras cada parte (1920 × 1080)': 'Free layout · drag each part (1920 × 1080)',
    'Juego:': 'Game:', 'pantalla completa': 'fullscreen', 'Tableta': 'Tablet', 'Diana': 'Target', 'Resultados': 'Results',
    'Perfiles': 'Profiles', 'Un perfil guarda todo el estilo. "Guardar como" usa lo último guardado.': 'A profile stores the whole style. "Save as" uses what you last saved.',
    'Cargar': 'Load', 'Borrar': 'Delete', 'Nombre del perfil': 'Profile name', 'Guardar como': 'Save as', '(sin perfiles)': '(no profiles)',
    'Detectar': 'Detect', 'Examinar': 'Browse', 'Subir': 'Upload', '(ninguna)': '(none)', 'Copiar': 'Copy', 'Opacidad': 'Opacity',
    'Idioma': 'Language',
    // tooltips
    'Vuelve todo el estilo a los valores por defecto (no cambia la ruta del driver)': 'Resets the whole style to defaults (keeps the driver path)',
    'Cómo lo vas a usar': 'How you will use it',
    'Muestra en la vista previa el resumen de tu última partida (o uno de ejemplo)': 'Shows the summary of your last play in the preview (or a sample one)',
    'Juntos: una sola fuente con todo. Separados: una fuente por parte, para ocultarlas o moverlas por separado en OBS.': 'Together: one source with everything. Separate: one source per part, to hide or move them separately in OBS.',
    'Tu precisión: dónde le pegas a los círculos': 'Your accuracy: where you hit the circles', 'El panel aparece al terminar o fallar una partida': 'The panel shows up when you finish or fail a map',
    'Aplica los colores de lápiz, estela y área de este estilo': 'Applies this style\'s pen, trail and area colors',
    'Buscar el driver automáticamente': 'Find the driver automatically', 'Elegir el archivo con el explorador de Windows': 'Pick the file with Windows Explorer',
    'Subir una imagen nueva': 'Upload a new image', 'Volver al valor por defecto': 'Back to default',
    // nav
    'OTD o hawku, config': 'OTD or hawku, config', 'Imagen, fondo, borde': 'Image, background, border', 'Borde e imagen': 'Border and image',
    'Color, estela, imagen': 'Color, trail, image', 'Notas, panel, cuándo se ve': 'Notes, panel, when it shows', 'Disposición y escala': 'Layout and scale',
    'Guardar y cargar estilos': 'Save and load styles', 'Medidas y escala': 'Size text and scale', 'Cálido': 'Warm',
    // estado
    'Cambios sin guardar': 'Unsaved changes', 'Guardado': 'Saved', 'Perfil guardado': 'Profile saved', 'Perfil cargado': 'Profile loaded', 'Perfil borrado': 'Profile deleted',
    'Escribe un nombre para el perfil': 'Type a name for the profile', 'URL copiada': 'URL copied', 'Buscando el driver…': 'Looking for the driver…',
    'Elige el archivo en la ventana que se abrió…': 'Pick the file in the window that opened…',
    'Vista previa con datos de ejemplo (todavía no hay partidas guardadas)': 'Preview with sample data (no saved plays yet)',
    'Vista previa de tu última partida': 'Preview of your last play',
    '¿Volver todo el estilo a los valores por defecto? Puedes deshacerlo antes de guardar.': 'Reset the whole style to defaults? You can undo it before saving.',
    'Driver no detectado': 'Driver not found', 'TabletDriver (hawku)': 'TabletDriver (hawku)', 'tosu conectado': 'tosu connected', 'tosu no está abierto': 'tosu is not open',
    // ---- campos
    'Driver': 'Driver', 'Automático usa el driver que esté abierto. Elige uno fijo solo si tienes los dos instalados y detecta el equivocado.': 'Automatic uses whichever driver is open. Pick one only if you have both installed and it detects the wrong one.',
    'Automático': 'Automatic', 'config.xml de TabletDriver': 'TabletDriver config.xml',
    'Archivo de configuración de tu TabletDriver (carpeta del driver > config > config.xml). La app lo encuentra sola si el driver está abierto o en una carpeta típica. Si no, usa Detectar o Examinar.': 'Your TabletDriver settings file (driver folder > config > config.xml). The app finds it by itself if the driver is open or was opened before. Otherwise use Detect or Browse.',
    'Tu tableta': 'Your tablet', 'Imagen / cover de la tableta': 'Tablet image / cover',
    'Foto de tu tableta o tu cover IRL (también GIF animado). Se dibuja a la medida real de la tableta. Usa "Subir" para agregar una nueva.': 'A photo of your tablet or your IRL cover (animated GIFs too). Drawn at the tablet\'s real size. Use "Upload" to add a new one.',
    'Opacidad de la imagen': 'Image opacity', 'Qué tan visible es la imagen de la tableta. 1 = totalmente visible, 0 = invisible.': 'How visible the tablet image is. 1 = fully visible, 0 = invisible.',
    'Ajuste de imágenes': 'Image fit', 'Cómo se acomodan las imágenes. Cubrir: llena todo y recorta lo que sobra. Contener: se ve entera aunque queden bordes. Estirar: llena todo deformando la imagen.': 'How images are fitted. Cover: fills everything and crops the rest. Contain: shows the whole image, maybe with borders. Stretch: fills everything, distorting the image.',
    'Cubrir (recorta)': 'Cover (crops)', 'Contener': 'Contain', 'Estirar': 'Stretch', 'Color de la tableta': 'Tablet color',
    'Color de la tableta cuando no tiene imagen (o detrás de la imagen si la imagen es transparente).': 'Tablet color when it has no image (or behind a transparent image).',
    'Color del borde': 'Border color', 'Color de la línea alrededor de la tableta.': 'Color of the line around the tablet.', 'Grosor del borde': 'Border width',
    'Ancho de la línea alrededor de la tableta en píxeles. 0 la oculta.': 'Width of the line around the tablet in pixels. 0 hides it.',
    'Esquinas redondeadas': 'Rounded corners', 'Cuánto se redondean las esquinas de la tableta. 0 = esquinas rectas.': 'How rounded the tablet corners are. 0 = square corners.',
    'Área activa': 'Active area', 'Color del área': 'Area color', 'Color del borde del área activa; el relleno usa el mismo color, suave.': 'Color of the active area border; the fill uses the same color, softly.',
    'Grosor del borde del área': 'Area border width', 'Ancho de la línea del área en píxeles. 0 la oculta.': 'Width of the area line in pixels. 0 hides it.',
    'Imagen dentro del área': 'Image inside the area', 'Imagen opcional dentro del área activa, por ejemplo un logo, un patrón o un GIF animado.': 'Optional image inside the active area, like a logo, a pattern or an animated GIF.',
    'Opacidad de la imagen del área': 'Area image opacity', 'Qué tan visible es la imagen del área.': 'How visible the area image is.',
    'Lápiz': 'Pen', 'Color del lápiz': 'Pen color', 'Color del punto que muestra dónde está tu lápiz.': 'Color of the dot that shows where your pen is.',
    'Tamaño del lápiz': 'Pen size', 'Radio del punto del lápiz en píxeles.': 'Radius of the pen dot in pixels.', 'Color de la estela': 'Trail color',
    'Color del rastro que deja el lápiz al moverse.': 'Color of the trail the pen leaves as it moves.', 'Largo de la estela': 'Trail length',
    'Cuántas posiciones anteriores se dibujan en el rastro. 0 = sin estela.': 'How many previous positions the trail draws. 0 = no trail.',
    'Skin del lápiz (imagen)': 'Pen skin (image)', 'Imagen que reemplaza al punto, por ejemplo el cursor de tu skin de osu!. Si está vacía se usa el punto de color.': 'An image that replaces the dot, like the cursor from your osu! skin. Empty = the colored dot.',
    'Escala de la skin': 'Skin scale', 'Tamaño de la skin del lápiz, relativo al tamaño del punto.': 'Size of the pen skin, relative to the dot size.',
    'Partida (tosu)': 'Gameplay (tosu)', 'Conectar con tosu': 'Connect to tosu',
    'Lee los datos de osu! desde tosu (tiene que estar abierto). Al terminar una canción muestra tu mapa de calor y tus miss sobre la tableta.': 'Reads osu! data from tosu (it must be open). After a song it shows your heatmap and your misses on the tablet.',
    'Cuándo se ve el overlay': 'When the overlay shows',
    'Solo al jugar: aparece con un fundido al empezar un mapa, queda en el resumen y se va al volver al menú (ideal con el juego a pantalla completa en el stream). Siempre: queda fijo, para cuando usas un overlay alrededor del juego achicado en OBS. Sin tosu abierto se ve siempre.': 'Only while playing: fades in when a map starts, stays on the summary and leaves when you go back to the menu (ideal with a fullscreen game on stream). Always: stays fixed, for layouts around a shrunk game in OBS. Without tosu it always shows.',
    'Solo al jugar (y en el resumen)': 'Only while playing (and on the summary)', 'Siempre': 'Always', 'Notas en vivo sobre la tableta': 'Live notes on the tablet',
    'Mientras juegas se dibujan los círculos, sliders y spinners del mapa en el lugar de tu tableta donde tienes que tocarlos, con su círculo de aproximación. Así se ve tu lápiz yendo a cada nota.': 'While you play, the map\'s circles, sliders and spinners are drawn where you have to hit them on your tablet, with approach circles. You can see your pen going to each note.',
    'Estilo de las notas': 'Note style',
    'Los círculos sobre la tableta son chicos: dibujados (la opción por defecto) se ven nítidos y usan los colores de combo de tu skin de osu! con números. "Imágenes de mi skin" usa tus PNG (hitcircle, approach circle, números), que en tamaño chico pueden verse menos definidos.': 'Circles on the tablet are small: drawn ones (the default) look sharp and use your osu! skin combo colors with numbers. "My skin\'s images" uses your PNGs (hitcircle, approach circle, numbers), which can look less sharp when small.',
    'Círculos nítidos con los colores de mi skin': 'Sharp circles with my skin\'s colors', 'Imágenes de mi skin': 'My skin\'s images', 'Un solo color': 'One color',
    'Círculos nítidos con mis colores': 'Sharp circles with my colors', 'Color de las notas': 'Note color',
    'Color de combo 1': 'Combo color 1', 'Color de combo 2': 'Combo color 2', 'Color de combo 3': 'Combo color 3', 'Color de combo 4': 'Combo color 4',
    'Los combos van rotando entre estos colores, como los de una skin.': 'Combos cycle through these colors, like a skin\'s.',
    'Color de los círculos, la bola del slider y el círculo de aproximación.': 'Color of the circles, the slider ball and the approach circle.',
    'Números de combo': 'Combo numbers', 'Muestra los números de combo de tu skin sobre cada círculo.': 'Shows your skin\'s combo numbers on each circle.',
    'Opacidad de las notas': 'Note opacity', 'Qué tan visibles son las notas sobre la tableta.': 'How visible the notes are on the tablet.',
    'Panel en vivo mientras juegas': 'Live panel while playing',
    'El panel de datos se ve también durante la partida y se actualiza al instante: miss, 300/100/50, precisión y zona usada. Al terminar pasa al resumen completo.': 'The stats panel also shows while playing and updates instantly: misses, 300/100/50, accuracy and used area. At the end it turns into the full summary.',
    'Imagen de fondo del panel': 'Panel background image', 'Imagen (o GIF animado) para el fondo del panel de datos. Si eliges una, reemplaza al fondo del mapa.': 'An image (or animated GIF) for the stats panel background. If you pick one, it replaces the map background.',
    'Diseño': 'Layout', 'Tamaño de textos y marcas': 'Text and marker size',
    'Agranda o achica todos los textos, los miss y la diana a la vez. Ya se ajustan solos al tamaño del overlay; usa esto solo si los quieres más grandes o más chicos.': 'Makes all text, misses and the target bigger or smaller at once. They already adapt to the overlay size; use this only if you want them bigger or smaller.',
    'Disposición del resumen': 'Summary layout', 'Automática pone los datos a la derecha si la fuente es ancha (esquina, barra) y abajo si es alta (columna al lado del juego).': 'Automatic puts the stats on the right for wide sources (corner, bar) and below for tall ones (column next to the game).',
    'Automática (según la forma de la fuente)': 'Automatic (by source shape)', 'Horizontal: datos a la derecha': 'Horizontal: stats on the right', 'Vertical: datos abajo': 'Vertical: stats below',
    'Elige el idioma de la app. Automático usa el de tu sistema.': 'Choose the app language. Automatic uses your system\'s.',
    'Automático (sistema)': 'Automatic (system)',
    // ---- overlay
    'miss': 'miss', 'dentro del círculo': 'inside the circle', 'error de aim': 'aim error', 'miss del círculo': 'miss distance', 'del área usada': 'of area used',
    'centrado': 'centered', 'REPETICIÓN': 'REPLAY', 'FALLASTE': 'FAILED', 'SALISTE': 'QUIT', 'área': 'area', 'tableta': 'tablet',
    'Sin conexión con mimic (¿está abierta la app?)': 'No connection to mimic (is the app open?)',
  };
  // Frases con números: [patrón, reemplazo]
  const EN_RX = [
    [/^Fuente de navegador en OBS: (\d+) × (\d+) \(en Propiedades, sin achicarla con el mouse\)$/, 'OBS Browser Source: $1 × $2 (set it in Properties, don\'t resize it with the mouse)'],
    [/^(Cada fuente|Fuente de navegador) en OBS: 1920 × 1080 en la posición 0, 0 \(cubre toda la escena; el fondo es transparente\)$/, (m, a) => (a === 'Cada fuente' ? 'Each source' : 'Browser Source') + ' in OBS: 1920 × 1080 at position 0, 0 (covers the whole scene; transparent background)'],
    [/^Cada fuente en OBS: del tamaño que quieras \(en Propiedades\); cada parte llena su fuente$/, 'Each source in OBS: any size you want (in Properties); each part fills its source'],
    [/^URL copiada \((.+)\)$/, 'URL copied ($1)'], [/^Encontrado(.*)\. Pulsa Guardar\.$/, 'Found$1. Press Save.'],
    [/^Volver al valor por defecto: (.+)$/, 'Back to default: $1'], [/^OpenTabletDriver \(sin plugin\)$/, 'OpenTabletDriver (no plugin)'],
  ];
  let lang = 'es';
  const sys = () => ((navigator.languages && navigator.languages[0]) || navigator.language || 'es').toLowerCase().startsWith('es') ? 'es' : 'en';
  function setLang(v) { lang = v === 'en' || v === 'es' ? v : sys(); document.documentElement.lang = lang; }
  function tr(s) {
    if (lang === 'es' || typeof s !== 'string') return s;
    const t = s.trim(); if (!t) return s;
    if (EN[t] !== undefined) return s.replace(t, EN[t]);
    for (const [rx, rep] of EN_RX) if (rx.test(t)) return s.replace(t, t.replace(rx, rep));
    return s;
  }
  // Traduce un árbol del DOM (texto, title, placeholder, aria-label) y lo que se agregue después
  function translateDOM(root) {
    if (lang === 'es') return;
    const walk = n => {
      if (n.nodeType === 3) { const v = tr(n.nodeValue); if (v !== n.nodeValue) n.nodeValue = v; return; }
      if (n.nodeType !== 1 || n.tagName === 'SCRIPT' || n.tagName === 'STYLE') return;
      for (const a of ['title', 'placeholder', 'aria-label']) if (n.hasAttribute(a)) { const v = tr(n.getAttribute(a)); if (v !== n.getAttribute(a)) n.setAttribute(a, v); }
      n.childNodes.forEach(walk);
    };
    walk(root);
  }
  let obs = null;
  function autoTranslate() {
    if (obs) obs.disconnect();
    if (lang === 'es') return;
    translateDOM(document.body);
    obs = new MutationObserver(ms => ms.forEach(m => {
      if (m.type === 'characterData') { const v = tr(m.target.nodeValue); if (v !== m.target.nodeValue) m.target.nodeValue = v; }
      else if (m.type === 'attributes') { const v = tr(m.target.getAttribute(m.attributeName)); if (v !== m.target.getAttribute(m.attributeName)) m.target.setAttribute(m.attributeName, v); }
      else m.addedNodes.forEach(translateDOM);
    }));
    obs.observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['title', 'placeholder', 'aria-label'] });
  }
  setLang('auto');
  window.I18N = { tr, setLang, autoTranslate, get lang() { return lang; } };
})();
