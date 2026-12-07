# mimic

**Tu tableta de osu!, en vivo en el stream.** mimic es un overlay para OBS que muestra tu tableta a tamaño real, tu área activa exacta y tu lápiz en tiempo real. Los mismos datos (posición, área, tamaño, rotación) quedan disponibles para cualquier otro overlay.

[English](README.md)

![Personalizar](capturas/personalizar-mim.png)

## Qué muestra

- **Tu tableta a escala real** con tu área activa, leída directo del driver. Si cambiás el área en el driver, el overlay la sigue.
- **Tu lápiz en tiempo real**, con estela, y presión y hover si usás el plugin de OpenTabletDriver.
- **Las medidas del área** en milímetros debajo de la tableta.

## Funciona con

- **OpenTabletDriver** (con el plugin incluido para la posición exacta y la presión) y **TabletDriver de hawku / Devocub**. La app encuentra tu driver sola.
- **OBS** con una Fuente de navegador. Por ahora solo Windows.

mimic.exe es una app nativa chica (menos de 1 MB y pocos MB de RAM).

## Datos para otros overlays

mimic.exe sirve los datos de la tableta en `http://127.0.0.1:7373`, para usarlos desde tu propio overlay (por ejemplo, un contador de tosu):

- `GET /api/tableta`: foto del momento. `config.full` (tamaño de la tableta en mm), `config.area` (`w`, `h`, centro `cx`/`cy` y `rot` en grados), `config.corners` (esquinas del área en mm), `config.screen` y `pen` (`x`, `y` en mm, `inside`, y `p` de presión con el plugin de OTD).
- `GET /events`: lo mismo en vivo (Server-Sent Events). Llega `{"type":"config",...}` cuando cambia el área y `{"type":"pen",...}` cada vez que se mueve el lápiz, hasta 240 veces por segundo.

```js
const es = new EventSource('http://127.0.0.1:7373/events');
es.onmessage = e => { const d = JSON.parse(e.data); if (d.type === 'pen') console.log(d.x, d.y); };
```

## Instalar

Descargalo desde [Releases](../../releases):

- **mimic-setup.exe**: instala la app, puede iniciarla con Windows e instalar el plugin de OpenTabletDriver.
- **mimic-portable.zip**: descomprimí y abrí `mimic.exe`. No instala nada; tus ajustes quedan en esa carpeta.

El .exe todavía no está firmado, así que Windows puede mostrar "Windows protegió su PC": tocá **Más información › Ejecutar de todas formas**.

### Primeros pasos

1. Abrí mimic. Aparece un ícono junto al reloj: rosa si todo anda, gris si falta el driver.
2. Si usás OpenTabletDriver: corré `instalar-plugin-otd.bat` (el instalador puede hacerlo), reiniciá OTD y activá el filtro **mimic (overlay OBS)**.
3. Clic derecho en el ícono › **Copiar URL para OBS**. En OBS agregá una **Fuente de navegador** con esa URL y el tamaño que indica Personalizar (por ejemplo 640 × 360). Dejala en 60 FPS: más no se ve en el stream y le saca rendimiento a osu!.
4. Clic derecho › **Personalizar** para cambiar colores, imágenes, disposición e idioma (Español / English).

## Personalizar

Elegí cómo streameás (esquina a pantalla completa, columna al lado del juego, barra abajo o acomodo libre arrastrando cada parte), mandá todo en una fuente o una por parte, y cambiá tableta, área y lápiz con colores, imágenes y GIFs animados. Los perfiles guardan estilos completos.

## Desde el código

mimic.exe está escrito en Rust (`nativo/`); el overlay y Personalizar son HTML en `overlay/`.

```
cd nativo
cargo run -- --res ..          # app de bandeja usando overlay/ del repo
cargo run -- --res .. --demo   # sin tableta: cursor simulado
```

Las descargas se arman en Windows con `empaquetar\construir.bat` (necesita Rust, y [Inno Setup](https://jrsoftware.org/isdl.php) para el instalador). Al subir una etiqueta `v*`, GitHub Actions las arma y publica un Release.

## Dónde se guardan tus datos

Instalada: `%APPDATA%\mimic`. Portable o desde el código: la carpeta de la app. Ahí quedan los ajustes, las imágenes que subas y los perfiles.

## Licencia

[MIT](LICENSE). Fuentes: Inter, Space Grotesk y JetBrains Mono (SIL Open Font License).
