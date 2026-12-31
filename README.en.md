<p align="center"><img src="docs/portada.webp" alt="BrumaDesk: the name emerges from the mist on a glass panel" width="100%"></p>

<p align="center"><b>A glass dock, folder boxes, widgets and top bar for Windows 11.</b><br>Written in Rust, with no embedded browser. Uses 20 to 30 MB of memory.</p>

<p align="center"><a href="https://github.com/gaboquirogaper/BrumaDesk/releases/download/v0.2.1/BrumaDesk-0.2.1-windows-x64.zip"><img src="docs/download.svg" alt="Download BrumaDesk 0.2.1 for Windows 11" height="48"></a></p>

<p align="center"><a href="README.md">Español</a> · <b>English</b></p>

![Desktop with dock, folder boxes, widgets and top bar](docs/captura.png)

*Bruma* is Spanish for mist. The interface is currently in Spanish only.

## What it does

### A dock that replaces the taskbar
It magnifies under the cursor, marks open apps and hides when a window covers it. Inside a full-screen game, the Windows key brings it back along with the top bar. Right-click to close an app or end its task.

![The dock magnifies under the cursor](docs/dock.webp)

### Workspaces
Each workspace has its own folders, apps, widgets and theme. Switch and customize them from the top bar.

![Switching between the Personal, Work and Study workspaces](docs/espacios.webp)

### Quick view
Pick a file in a box and press the space bar: photos, videos, PDFs or text, without opening them. Arrow keys go to the next one.

![Quick view of two photos, a PDF and a text file](docs/vista.webp)

### Window overview
Every open window as a thumbnail, with `Ctrl+Alt+V` or from the dock.

![Thumbnails of the open windows](docs/ventanas.webp)

### Five themes
Cristal, Noche, Nieve, Aurora and Brasa. In Cristal, the accent colour comes from your wallpaper.

![Bruma's five themes](docs/temas.webp)

### App and file search
Press `Ctrl+Alt+B`, type, hit Enter. The index stays on your PC.

![Searching for an app and a folder](docs/buscador.webp)

### Control centre
Music with cover art and waves, volume, microphone and sound output from the top bar.

![Control centre](docs/centro.webp)

### Adjust everything live
Sizes and transparency change as you drag.

![Live settings](docs/ajustes.webp)

### Also
- **Boxes** that show folders on the desktop. Bruma never moves, renames or deletes your files.
- **Loose files:** choose what stays in the box and what sits on the wallpaper.
- **Blurred glass** behind File Explorer windows.
- **Widgets** for clock, calendar, system and weather (off by default).
- **Your wallpaper is left alone:** the accent colour comes from it.

## Install
1. [Download the .zip](https://github.com/gaboquirogaper/BrumaDesk/releases/download/v0.2.1/BrumaDesk-0.2.1-windows-x64.zip) and extract everything to a folder of your own.
2. Run `Bruma.exe`. No installer or admin rights needed.
3. The first run asks whether to open it when Windows starts, and adds **BrumaDesk** to the Start menu.

The program is not signed, so Windows may show "Windows protected your PC". If you downloaded it from here, choose **More info** → **Run anyway**.

To quit, right-click any panel → **Salir de Bruma**. The Windows taskbar and desktop icons come back.

### Build from source
With [Rust](https://rustup.rs) installed:

```powershell
cargo build --release
```

The program ends up at `target\release\bruma.exe`.

## Status
First version, tested on a single Windows 11 Pro PC with one monitor. Multiple monitors and full-screen games are untested.

## Privacy
Bruma sends no data unless you turn on the weather widget: it then asks [Open-Meteo](https://open-meteo.com) for the city you type and its forecast every 30 minutes. Next to the executable it stores your settings (`bruma.ini`) and the names, paths and dates of your files for search (`bruma-indice.txt`). Do not share those two files.

## Credits
Design ideas: Atrium Desktop, Azr and DeskBox. No code was copied from any of them. The images show a demo desktop with a wallpaper generated in code.

## License
[MIT](LICENSE)
