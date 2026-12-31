# Guía de BrumaDesk

Dock, cajas de carpetas y widgets de vidrio para Windows 11. Abre `Bruma.exe`.

## Uso
- **Dock:** clic abre, cambia o minimiza. Clic central abre otra ventana. Arrastra para reordenar. Suelta una app encima para agregarla. Se esconde si una ventana lo tapa; lleva el cursor al borde inferior de la pantalla para verlo. El primer icono abre Inicio.
- **Clic derecho en una app del dock:** "Cerrar" se lo pide a la app, que puede preguntarte si quieres guardar. "Finalizar tarea" la termina de golpe y pierdes lo no guardado. También abre el Administrador de tareas.
- **Clic derecho en el icono de Inicio:** Administrador de tareas, Configuración, Explorador, Ejecutar, Terminal, dispositivos, discos, red, bloquear, suspender, cerrar sesión, reiniciar y apagar. Cerrar sesión, reiniciar y apagar piden confirmación.
- **Cajas:** arrastra el título para mover y la esquina inferior derecha para cambiar el tamaño. Doble clic en el título para plegar y en un archivo para abrirlo.
- **Barra superior:** música, micrófono (clic silencia), volumen (rueda para subir o bajar, clic central silencia), red, buscador, centro de control, y fecha con notificaciones. La flecha muestra unos segundos la barra de Windows, para usar los iconos junto al reloj.
- **Buscador:** `Ctrl+Alt+B` o la lupa. Flechas y Enter para abrir; `Ctrl+Enter` muestra el archivo en su carpeta; Esc cierra. El atajo se cambia en el menú.
- **Ajustes de Bruma:** en el menú o en el botón "Tamaños y ajustes de Bruma" del centro de control. Cambia en vivo el tamaño del dock, su ampliación, la barra superior, los iconos de las cajas y los widgets. También funciona la rueda del mouse sobre cada deslizador.
- **Salida de sonido:** en el centro de control, "Reproducir en" elige por dónde suena el PC.
- **Iconos del escritorio:** si una caja ya muestra el escritorio, los iconos del fondo se ocultan para no repetirse. Tus archivos no se mueven. Se apaga en Ajustes y vuelven al salir.
- **Archivos sueltos:** arrastra un archivo desde la caja del escritorio al fondo para dejarlo a la vista, y de vuelta a la caja para guardarlo. Solo cambia dónde se muestra. También puedes arrastrarlo a otra app.
- **Espacios de trabajo:** los cuatro cuadritos de la barra superior, junto al centro de control. Clic en un espacio para cambiar, en el lápiz para ponerle nombre y elegir sus carpetas y apps, y en "Agregar espacio" para crear otro (hasta 9). Cada uno recuerda también sus widgets y su tema. Cambiar de espacio no cierra ventanas, y quitar uno no borra archivos.
- **Vista rápida:** clic en un archivo de una caja y barra espaciadora. Muestra fotos, videos, audio, PDF y texto. Izquierda y derecha cambian de archivo; arriba y abajo pasan las páginas; espacio o Esc cierran. Los archivos que solo están en la nube no se descargan.
- **Vista de ventanas:** `Ctrl+Alt+V` o el segundo icono del dock. Clic o Enter para ir a una ventana, la X para cerrarla, Esc para salir.
- **Juegos y video a pantalla completa:** la barra y el dock se esconden. La tecla Windows los trae encima; se van con un clic en el juego, con la tecla Windows otra vez o tras 6 segundos sin usarlos. En juegos con pantalla completa exclusiva o abiertos como administrador puede no funcionar: usa el modo "ventana sin bordes".
- **Temas:** Cristal, Noche, Nieve, Aurora y Brasa, en Ajustes de Bruma o en el menú.
- **Música:** la barra muestra ondas que siguen el sonido; el centro de control añade la carátula.
- **Clima:** apagado de fábrica, porque usa internet. Se enciende en el menú, Widgets, y pide tu ciudad. Bruma consulta en Open-Meteo la ciudad que escribes y su pronóstico cada 30 minutos.
- **Carpetas abiertas:** las ventanas del Explorador tienen vidrio con desenfoque detrás. Su transparencia y la del vidrio de Bruma se ajustan por separado.
- **Notch:** si usas una app de este tipo, puede quedar pegada al borde y por delante de la barra. Agrega el título de su ventana en `bruma.ini`: `encima=Título|Otro`. Si esa app se abrió como administrador, Windows no deja que Bruma la mueva: ciérrala y ábrela normal.
- **Menú:** clic en las tres barras de arriba a la izquierda, o clic derecho en cualquier panel. Ahí están las cajas nuevas, los widgets, la transparencia del Explorador y "Salir".

Las cajas solo muestran carpetas: Bruma no mueve, renombra ni borra archivos.
El buscador guarda en `bruma-indice.txt` los nombres, rutas y fechas de tus archivos, nunca su contenido, y no los envía a ningún lado. Cubre tu carpeta personal y los demás discos internos; omite carpetas ocultas, de sistema y de programas instalados.

Al salir vuelven la barra de tareas y la opacidad normal del Explorador. Si Bruma falla, un proceso vigilante devuelve la barra. Si aun así faltara (por ejemplo, tras un apagón), abre Bruma y sal desde su menú, o quita "Ocultar automáticamente la barra de tareas" en Configuración de Windows.

## Archivos
- `bruma.ini`: tu configuración. Bórralo para empezar de cero.
- `compilar.ps1`: vuelve a generar `Bruma.exe` (cierra Bruma antes).
- `.herramientas` y `target`: compilador local y temporales, si los tienes. Bruma no los necesita para funcionar.

## Referencias
Ideas de diseño: Atrium Desktop (MIT), Azr (PolyForm Noncommercial) y DeskBox (GPL-3.0). No se copió código de ninguno.
