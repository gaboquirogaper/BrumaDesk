<p align="center"><img src="docs/portada.webp" alt="BrumaDesk: the name emerges from the mist on a glass panel" width="100%"></p>

<p align="center"><b>A glass dock, folder boxes, widgets and top bar for Windows 11.</b><br>Written in Rust, with no embedded browser. Uses 30 to 40 MB of memory.</p>

<p align="center"><a href="README.md">Español</a> · <b>English</b></p>

![Desktop with dock, folder boxes, widgets and top bar](docs/captura.png)

*Bruma* is Spanish for mist. The interface is currently in Spanish only.

## What it does

### A dock that replaces the taskbar
It magnifies under the cursor, marks open apps and hides when a window covers it. Right-click to close an app or end its task.

![The dock magnifies under the cursor](docs/dock.webp)

### App and file search
Press `Ctrl+Alt+B`, type, hit Enter. The index stays on your PC.

![Searching for an app and a folder](docs/buscador.webp)

### Control centre
Music, volume, microphone and sound output from the top bar.

![Control centre](docs/centro.webp)

### Adjust everything live
Sizes and transparency change as you drag.

![Live settings](docs/ajustes.webp)

### Also
- **Boxes** that show folders on the desktop. Bruma never moves, renames or deletes your files.
- **Loose files:** choose what stays in the box and what sits on the wallpaper.
- **Blurred glass** behind File Explorer windows.
- **Widgets** for clock, calendar and system.
- **Your wallpaper is left alone:** the accent colour comes from it.

## Install
You need Windows 11 and [Rust](https://rustup.rs).

```powershell
cargo build --release
```

Run `target\release\bruma.exe`. No installer or admin rights needed. To quit, right-click any panel → **Salir de Bruma**. The Windows taskbar and desktop icons come back.

## Status
First version, tested on a single Windows 11 Pro PC with one monitor. Multiple monitors and full-screen games are untested.

## Privacy
Bruma sends no data. Next to the executable it stores your settings (`bruma.ini`) and the names, paths and dates of your files for search (`bruma-indice.txt`). Do not share those two files.

## Credits
Design ideas: Atrium Desktop, Azr and DeskBox. No code was copied from any of them. The images show a demo desktop with a wallpaper generated in code.

## License
[MIT](LICENSE)
