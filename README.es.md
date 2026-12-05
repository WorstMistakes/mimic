# mimic

**Tu tableta de osu!, en vivo en el stream.** mimic es un overlay para OBS que muestra tu tableta a tamaño real, tu área activa exacta y tu lápiz en tiempo real, con las notas del mapa y tus estadísticas de aim desde [tosu](https://github.com/KotRikD/tosu).

[English](README.md)

![Personalizar](capturas/personalizar-mim.png)

## Qué muestra

- **Tu tableta a escala real** con tu área activa, leída directo del driver. Si cambiás el área en el driver, el overlay la sigue.
- **Tu lápiz en tiempo real**, con estela, y presión y hover si usás el plugin de OpenTabletDriver.
- **Las notas del mapa sobre tu tableta** mientras jugás: círculos, sliders y spinners donde tenés que tocarlos, con círculos de aproximación, colores de combo y números de tu skin. Con HR se dan vuelta igual que en el juego.
- **Un panel en vivo**: miss, 300/100/50, precisión de aim, error de aim en mm y cuánto del área usaste, sobre el fondo del mapa con estrellas y BPM.
- **Un resumen al terminar**: mapa de calor de dónde estuvo tu lápiz, cada miss (dónde estaba el círculo y dónde tu lápiz) y una diana con tu desvío promedio.
- **Detecta las repeticiones** y nunca las guarda como partidas tuyas.

| Juego a pantalla completa, esquina | Juego al lado de una columna | Notas en vivo |
|---|---|---|
| ![](capturas/twitch-esquina.png) | ![](capturas/twitch-columna.png) | ![](capturas/notas-en-vivo.png) |

## Funciona con

- **OpenTabletDriver** (con el plugin incluido para la posición exacta y la presión) y **TabletDriver de hawku / Devocub**. La app encuentra tu driver sola.
- **tosu** para los datos del juego (opcional: sin tosu igual ves la tableta y el lápiz).
- **OBS** con una Fuente de navegador, o el **overlay dentro del juego de tosu**: mimic se instala solo como contador de tosu. Por ahora solo Windows.

mimic.exe es una app nativa chica (menos de 1 MB y pocos MB de RAM). Los datos del juego los lee el overlay directo de tosu.

## Instalar

Descargalo desde [Releases](../../releases):

- **mimic-setup.exe**: instala la app, puede iniciarla con Windows e instalar el plugin de OpenTabletDriver.
- **mimic-portable.zip**: descomprimí y abrí `mimic.exe`. No instala nada; tus ajustes quedan en esa carpeta.

El .exe todavía no está firmado, así que Windows puede mostrar "Windows protegió su PC": tocá **Más información › Ejecutar de todas formas**.

### Primeros pasos

1. Abrí mimic. Aparece un ícono junto al reloj: rosa si todo anda, gris si falta el driver o tosu.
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

Instalada: `%APPDATA%\mimic`. Portable o desde el código: la carpeta de la app. Ahí quedan los ajustes, las imágenes que subas, los perfiles y las sesiones.

## Licencia

[MIT](LICENSE). Fuentes: Inter, Space Grotesk y JetBrains Mono (SIL Open Font License).
