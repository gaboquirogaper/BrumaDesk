<p align="center"><img src="docs/portada.webp" alt="BrumaDesk: el nombre aparece entre la niebla sobre un panel de vidrio" width="100%"></p>

<p align="center"><b>Dock, cajas, widgets y barra superior de vidrio para Windows 11.</b><br>Hecho en Rust, sin navegador incrustado. Usa entre 20 y 30 MB de memoria.</p>

<p align="center"><a href="https://github.com/gaboquirogaper/BrumaDesk/releases/download/v0.2.1/BrumaDesk-0.2.1-windows-x64.zip"><img src="docs/descargar.svg" alt="Descargar BrumaDesk 0.2.1 para Windows 11" height="48"></a></p>

<p align="center"><b>Español</b> · <a href="README.en.md">English</a> · <a href="docs/GUIA.md">Guía completa</a></p>

![Escritorio con dock, cajas de carpetas, widgets y barra superior](docs/captura.png)

## Qué hace

### Un dock que reemplaza la barra de tareas
Se amplía al pasar el cursor, marca las apps abiertas y se esconde cuando una ventana lo tapa. Dentro de un juego a pantalla completa, la tecla Windows lo trae junto con la barra. Con clic derecho puedes cerrar una app o finalizar su tarea.

![El dock se amplía al pasar el cursor](docs/dock.webp)

### Espacios de trabajo
Cada espacio tiene sus carpetas, apps, widgets y tema. Se cambian y personalizan desde la barra superior.

![Cambio entre los espacios Personal, Trabajo y Estudio](docs/espacios.webp)

### Vista rápida
Elige un archivo de una caja y pulsa la barra espaciadora: fotos, videos, PDF o texto, sin abrirlos. Con las flechas pasas al siguiente.

![Vista rápida de dos fotos, un PDF y un texto](docs/vista.webp)

### Vista de ventanas
Todas las ventanas abiertas en miniatura, con `Ctrl+Alt+V` o desde el dock.

![Miniaturas de las ventanas abiertas](docs/ventanas.webp)

### Cinco temas
Cristal, Noche, Nieve, Aurora y Brasa. En Cristal, el color de acento sale de tu fondo.

![Los cinco temas de Bruma](docs/temas.webp)

### Buscador de apps y archivos
`Ctrl+Alt+B`, escribe y Enter. El índice se queda en tu PC.

![Búsqueda de una app y una carpeta](docs/buscador.webp)

### Centro de control
Música con carátula y ondas, volumen, micrófono y salida de sonido desde la barra superior.

![Centro de control](docs/centro.webp)

### Todo a tu medida
Tamaños y transparencias cambian mientras mueves el deslizador.

![Ajustes en vivo](docs/ajustes.webp)

### Y además
- **Cajas** que muestran carpetas en el escritorio. Bruma no mueve, renombra ni borra tus archivos.
- **Archivos sueltos:** decide qué se ve en la caja y qué queda sobre el fondo.
- **Vidrio con desenfoque** detrás de las ventanas del Explorador.
- **Widgets** de reloj, calendario, sistema y clima (apagado de fábrica).
- **Tu fondo no se toca:** el color de acento sale de él.

## Instalación
1. [Descarga el .zip](https://github.com/gaboquirogaper/BrumaDesk/releases/download/v0.2.1/BrumaDesk-0.2.1-windows-x64.zip) y extrae todo en una carpeta tuya.
2. Abre `Bruma.exe`. No requiere instalador ni permisos de administrador.
3. La primera vez pregunta si quieres que se abra al iniciar Windows y se agrega al menú Inicio como **BrumaDesk**.

Como el programa no está firmado, Windows puede mostrar "Windows protegió su PC". Si lo descargaste de aquí, elige **Más información** → **Ejecutar de todas formas**.

Para salir: clic derecho en cualquier panel → **Salir de Bruma**. Al salir vuelven la barra de tareas y los iconos de Windows.

### Compilar desde el código
Con [Rust](https://rustup.rs) instalado:

```powershell
cargo build --release
```

El programa queda en `target\release\bruma.exe`.

## Estado
Es una primera versión. Se probó en un solo PC con Windows 11 Pro y un monitor. Falta probar varios monitores y juegos a pantalla completa.

## Privacidad
Bruma no envía datos, salvo que enciendas el widget del clima: entonces consulta en [Open-Meteo](https://open-meteo.com) la ciudad que escribas y su pronóstico cada 30 minutos. Guarda junto al ejecutable tu configuración (`bruma.ini`) y los nombres, rutas y fechas de tus archivos para el buscador (`bruma-indice.txt`). No compartas esos dos archivos.

## Créditos
Ideas de diseño: Atrium Desktop, Azr y DeskBox. No se copió código de ninguno. Las imágenes muestran un escritorio de demostración con un fondo generado por código.

## Licencia
[MIT](LICENSE): puedes usarlo, modificarlo y compartirlo si mantienes el aviso de autoría.
