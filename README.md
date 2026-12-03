# ocr-translate

A Linux (Wayland) and Windows screen OCR and translation popup tool.

## Description

`ocr-translate` lets you select any region of your screen, extract text with Tesseract OCR, and translate it via a local LLM or online translation API in a floating popup—without leaving your workflow or copying text manually.

It works as a five-step pipeline:

1. **Capture**: grabs a screenshot of the monitor under the cursor.
2. **Select**: opens a zoom/pan crop window (scroll to zoom, right-drag to pan, left-drag to select a rectangle).
3. **OCR**: runs the cropped image through Tesseract.
4. **Translate**: sends the recognized text to the configured provider—an OpenAI-compatible chat API (LM Studio, Ollama, OpenAI, DeepSeek, etc.), Google Translate, Microsoft/Azure ("Bing") Translator, or DeepL—with an optional ordered fallback chain.
5. **Popup + History**: displays the original and translated text, the provider used (`via <provider>`), and a copy button, while recording the entry to a local JSONL history file.

You can run `ocr-translate` as a system tray daemon (the default when invoked with no subcommand) or invoke one-shot and live-watching modes directly from the CLI. On Linux, it supports **Wayland only** (no X11 session support); **macOS is not supported**.

## Features

- **One-shot screen capture**: drag-select a region, OCR it, and view the translation in a popup (`ocr-translate capture`), bindable to a desktop hotkey.
- **System tray daemon**: single-instance tray icon with **Capture region**, **Live Clipboard Translate**, **Live Region Translate**, **History**, **Settings...**, and **Quit** menu items.
- **Live Clipboard Translate**: watches the clipboard and updates a translation popup in place as you copy new text.
- **Live Region Translate**: continuously polls one or more pinned screen regions and re-translates each independently when its text changes, with **Quick Capture**, **Show Regions**, inline rename/delete, and CLI IPC commands (`region-capture`, `region-show`, `region-delete`, `region-rename`).
- **Translation backends + fallback chain**: supports `openai_compatible`, `google_translate`, `bing_translate`, and `deepl_translate` (with `public` keyless or `private` authenticated modes for translation APIs) and tries `fallback_providers` in order if `active_provider` fails.
- **Vertical-text OCR**: supports Tesseract vertical models such as `jpn_vert` (paired with `psm: 5`) for manga and vertical layouts.
- **Settings GUI & config hot-reload**: edit configuration via the tray's **Settings...** window (`ocr-translate configure`), or edit the config file directly—the daemon polls for changes every ~2 seconds without restarting.
- **Local JSONL history**: stores translations in `history.jsonl`, browsable from the tray's **History** submenu or reopened via `ocr-translate show-history`.

## Dependencies

### Runtime

- **Linux AppImage** (simplest): self-contained—bundles Tesseract, Leptonica, GTK3, `libayatana-appindicator3`, and default `tessdata` (`eng`, `jpn`, `jpn_vert`). Requires:
  - A **Wayland** session (`xdg-desktop-portal` for screenshots; `org.freedesktop.portal.ScreenCast` + **PipeWire** for Live Region Translate)
  - **XWayland** (used to query pointer position and monitor geometry) or `hyprctl` in `PATH` on Hyprland
  - **OpenGL 2.0+**
- **Linux tarball (`.tar.gz`) or source build**: requires system **Tesseract** and **Leptonica** runtime packages (Arch: `tesseract leptonica`; Debian/Ubuntu: `libtesseract5 libleptonica-dev`), plus host libraries for `gtk+-3.0`, `ayatana-appindicator3-0.1` (or `appindicator3-0.1`), `libpipewire-0.3`, `wayland-client`, `xkbcommon`, `x11`, `xcb`, `xrandr`, `xi`, and `xcursor`, along with Wayland, `xdg-desktop-portal`, PipeWire, XWayland (or `hyprctl` on Hyprland), and OpenGL 2.0+.
- **Windows**: requires **OpenGL 2.0+**. The release `.zip` already bundles the Tesseract/Leptonica runtime DLLs and default `tessdata`; source builds require copying the vcpkg runtime DLLs and `tessdata` next to the executable.

### Build

- **Rust**: Edition 2021 via `rustup` (`stable`; no explicit MSRV is pinned in `Cargo.toml`).
- **Debian / Ubuntu** (exact CI build dependencies):
  ```sh
  sudo apt-get update
  sudo apt-get install -y \
    pkg-config clang libclang-dev \
    libtesseract-dev libleptonica-dev \
    libgtk-3-dev libayatana-appindicator3-dev \
    libx11-dev libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libxrandr-dev libxi-dev libxcursor-dev libxkbcommon-dev libwayland-dev \
    libpipewire-0.3-dev
  ```
- **Other Linux distributions**: install `pkg-config`, `clang` / `libclang` (for `bindgen`), and development headers matching the `pkg-config` / library names: `tesseract`, `lept` (Leptonica), `gtk+-3.0`, `ayatana-appindicator3-0.1` (or `appindicator3-0.1`), `libpipewire-0.3`, `wayland-client`, `xkbcommon`, `x11`, `xcb`, `xcb-render`, `xcb-shape`, `xcb-xfixes`, `xrandr`, `xi`, and `xcursor`.
- **Windows**:
  1. **Rust via [rustup](https://rustup.rs) (MSVC ABI)**:
     ```powershell
     rustup default stable-x64-pc-windows-msvc
     ```
     Avoid `choco install rust` (it installs a `-gnu` toolchain). If it is already installed, run `choco uninstall rust` and open a fresh terminal so Chocolatey's `bin` directory does not shadow `rustup` on `PATH`.
  2. **Visual Studio Build Tools**: install the **Desktop development with C++** workload for `link.exe`.
  3. **LLVM (`libclang`)**: install via `choco install llvm` or `winget install LLVM.LLVM` (ensure LLVM is on `PATH`, or set `LIBCLANG_PATH` to the directory containing `libclang.dll`).
  4. **Tesseract + Leptonica via [vcpkg](https://github.com/microsoft/vcpkg)**:
     ```powershell
     git clone https://github.com/microsoft/vcpkg.git C:\vcpkg
     C:\vcpkg\bootstrap-vcpkg.bat
     C:\vcpkg\vcpkg.exe install tesseract:x64-windows
     [System.Environment]::SetEnvironmentVariable('VCPKG_ROOT', 'C:\vcpkg', 'User')
     [System.Environment]::SetEnvironmentVariable('VCPKGRS_DYNAMIC', 'true', 'User')
     ```
     Open a fresh terminal after setting `VCPKG_ROOT` and `VCPKGRS_DYNAMIC`.

## Installation

Download a prebuilt artifact from the [Releases page](../../releases):

- **Linux AppImage** (`ocr-translate-<version>-x86_64.AppImage`):
  ```sh
  chmod +x ocr-translate-<version>-x86_64.AppImage
  ./ocr-translate-<version>-x86_64.AppImage
  ```
- **Linux tarball** (`ocr-translate-<version>-x86_64-linux.tar.gz`):
  Extract anywhere (for example `~/.local/share/ocr-translate`), keep the bundled `tessdata/` folder next to `ocr-translate`, and ensure Tesseract and Leptonica runtime packages are installed (see [Runtime](#runtime)). Optionally symlink `ocr-translate` into `~/.local/bin/`.
- **Windows archive** (`ocr-translate-<version>-x86_64-windows.zip`):
  Extract the archive and keep all `.dll` files and the `tessdata` folder next to `ocr-translate.exe`.

**OCR language data (`tessdata`)**: release packages bundle `eng`, `jpn`, and `jpn_vert` (matching the default `ocr.languages: jpn+eng+jpn_vert`). To add more languages, download `.traineddata` files from [`tesseract-ocr/tessdata_fast`](https://github.com/tesseract-ocr/tessdata_fast) (or `tessdata_best`) and place them in the `tessdata` folder next to the binary, or point `ocr.tessdata_dir` / `TESSDATA_PREFIX` to your tessdata directory.

## Building from source

Install the [Build dependencies](#build) for your platform, then clone and build:

```sh
git clone https://github.com/krakerz/ocr-translate
cd ocr-translate
cargo build --release --locked
```

The binary is written to `target/release/ocr-translate` (`target\release\ocr-translate.exe` on Windows).

On Windows, copy the vcpkg runtime DLLs next to the binary before running it:

```powershell
Copy-Item "$env:VCPKG_ROOT\installed\x64-windows\bin\*.dll" target\release\
```

For OCR language data on source builds, create a `tessdata` folder next to the binary with the `.traineddata` files matching `ocr.languages` (from `tesseract-ocr/tessdata_fast`), or set `ocr.tessdata_dir` / `TESSDATA_PREFIX`.

## Usage

Start the system tray daemon (default when no subcommand is given):

```sh
ocr-translate
```

Or run a one-shot screen capture and translation popup directly:

```sh
ocr-translate capture
```

On first run, if no config file exists yet, `ocr-translate` creates `~/.config/ocr-translation/config.yaml` on Linux (`%APPDATA%\ocr-translation\config.yaml` on Windows) along with `config.example.yaml` and `config.example.conf`. The default config uses `active_provider: lmstudio` (`http://localhost:1234/v1`) with `fallback_providers: [google]`. If you are not running LM Studio, switch `active_provider` (e.g. to `google`, which works without an API key) in `config.yaml` or via `ocr-translate configure`.

To test a provider without capturing the screen:

```sh
ocr-translate test-provider --provider google "Bonjour le monde"
```

### CLI commands

Global option: `-c, --config <PATH>` overrides the default config file path for any command.

| Command | Description |
| --- | --- |
| `ocr-translate` / `ocr-translate run` | Start the single-instance system tray daemon |
| `ocr-translate capture` | One-shot capture, crop, OCR, translate, and popup |
| `ocr-translate configure` | Open the Settings GUI (`ocr-translate: Settings`) |
| `ocr-translate watch-clipboard` | Start Live Clipboard Translate |
| `ocr-translate watch-region` | Start Live Region Translate |
| `ocr-translate region-capture` | Trigger Quick Capture in a running Live Region Translate session |
| `ocr-translate region-show` | Show labeled preview of watched regions in a running session |
| `ocr-translate region-delete <ID>` | Delete watched region `<ID>` in a running session |
| `ocr-translate region-rename <ID> <NAME>` | Rename watched region `<ID>` in a running session |
| `ocr-translate show-history <INDEX>` | Reopen a history entry (`0` = most recent) |
| `ocr-translate clear-history` | Clear local translation history |
| `ocr-translate test-provider [--provider <NAME>] [TEXT]` | Test a configured translation provider |
| `ocr-translate init-config [--format yaml\|conf] [--force]` | Write default config (`yaml` or INI `conf`) |

### Binding hotkeys

`ocr-translate` has no built-in global hotkey. Bind `ocr-translate capture` (and optionally `region-capture`, `region-show`, `region-delete`, or `region-rename`) in your desktop environment or compositor:

- **KDE Plasma**: System Settings → Shortcuts → add a custom command shortcut for `ocr-translate capture`.
- **GNOME**: Settings → Keyboard → Keyboard Shortcuts → Custom Shortcuts.
- **Sway / Hyprland**: bind in your compositor config, e.g. for Sway:
  ```
  bindsym $mod+Shift+o exec ocr-translate capture
  ```
- **Windows**: assign a shortcut key on a Start Menu or desktop shortcut pointing to `ocr-translate.exe capture`, or use a hotkey utility.

### Running as a systemd user service

```ini
# ~/.config/systemd/user/ocr-translate.service
[Unit]
Description=ocr-translate tray daemon

[Service]
ExecStart=%h/.cargo/bin/ocr-translate run
Restart=on-failure

[Install]
WantedBy=default.target
```

```sh
systemctl --user enable --now ocr-translate.service
```

### Configuration

Config files live in `~/.config/ocr-translation/` on Linux or `%APPDATA%\ocr-translation\` on Windows, checked in order: `config.yaml`, `config.yml`, `config.conf`. Both YAML and INI (`.conf`) formats are supported; see [`config/config.example.yaml`](config/config.example.yaml) and [`config/config.example.conf`](config/config.example.conf).

- **Settings GUI**: opening **Settings...** from the tray or running `ocr-translate configure` edits settings visually and always saves as YAML (writing `config.yaml` if your install was using `config.conf` or had no config yet).
- **Hot-reload**: while `ocr-translate run` is active, a background watcher checks the config file's modification time every ~2 seconds. Valid edits apply to the next capture, live session, or tray history refresh (an already-open live window keeps its initial settings until reopened). Invalid edits are ignored so the previous valid config stays active.
- **Key fields**:
  - `general.target_lang`, `general.source_lang`, `general.log_level`
  - `active_provider`, `fallback_providers`, `providers.<name>.kind` (`openai_compatible` | `google_translate` | `bing_translate` | `deepl_translate`), `providers.<name>.mode` (`public` | `private`)
  - `ocr.languages`, `ocr.tessdata_dir`, `ocr.psm`, `ocr.preprocess`
  - `capture.backend` (`built_in` | `external`), `capture.external_command`, `capture.external_timeout_secs`
  - `prompt.system`, `prompt.template` (`{source_lang}`, `{target_lang}`, `{text}`)
  - `popup`, `translate`, `history_popup` (window sizing, `font_size`, `always_on_top`, `auto_close_secs`)
  - `history.enabled`, `history.max_entries`, `history.tray_menu_entries`
  - `live_translate` (`show_source_by_default`, `poll_interval_ms`) and `region_translate` (`show_source_by_default`, `poll_interval_ms`, `capture_delay_secs`)
- **API keys**: prefer `api_key_env: SOME_ENV_VAR` over storing a literal `api_key` in plaintext on disk.

### Providers, fallback, and public/private modes

`active_provider` is tried first; if it fails (unreachable server, auth error, network failure), each entry in `fallback_providers` is tried in order until one succeeds.

`google_translate`, `bing_translate`, and `deepl_translate` support two modes:

- `mode: public`: uses an unofficial, keyless endpoint (no `prompt.system` / `prompt.template` is sent). DeepL `public` mode uses DeepL's `oneshot-free.www.deepl.com/v1/translate` endpoint. Unofficial endpoints can be rate-limited or change without notice.
- `mode: private`: uses the official authenticated API via `api_key` or `api_key_env` (plus `region` for multi-service Azure Translator resources). For DeepL `private` mode, keys ending in `:fx` automatically select `https://api-free.deepl.com`; Pro keys select `https://api.deepl.com`.

`openai_compatible` providers (LM Studio, Ollama, OpenAI, DeepSeek, etc.) use `base_url`, `model`, and optional `api_key` / `api_key_env` with `prompt.system` and `prompt.template`.

### Alternate capture backend

Setting `capture.backend: external` runs a shell command and reads the resulting image from the clipboard, skipping the built-in crop window:

```yaml
capture:
  backend: external
  external_command: "spectacle -r -b -c"
  external_timeout_secs: 10
```

Other examples: `grim -g "$(slurp)" - | wl-copy` (wlroots) or `gnome-screenshot -a -c` (GNOME).

### Live Clipboard Translate & Live Region Translate

- **Live Clipboard Translate** (`ocr-translate watch-clipboard`): polls the clipboard every `live_translate.poll_interval_ms` (default 500 ms) and updates the popup in place. Entries are not saved to history.
- **Live Region Translate** (`ocr-translate watch-region`): starts a continuous capture session (Linux: `org.freedesktop.portal.ScreenCast` via PipeWire; Windows: `xcap` DXGI Desktop Duplication), waits `region_translate.capture_delay_secs` (default 1 s), and lets you select one or more screen regions. Each region is polled every `region_translate.poll_interval_ms` (default 1000 ms) and re-translated independently when its OCR text changes. You can add (**+ Add Region**), rename, delete, preview (**Show Regions**), or run a **Quick Capture** (which records to history) from the window or via the `region-*` CLI commands.
- **Session concurrency**: Live Region Translate holds an active screen-capture session, so only **Live Clipboard Translate + one-shot `capture`** can run at the same time. Attempting another combination (such as starting `capture` or `watch-clipboard` while `watch-region` is open) prompts you to either **Cancel** or **Stop it and continue**.

### History

Translations from `capture` and Quick Capture are appended to `history.jsonl` next to your config file. Manage them via `history.enabled`, `history.max_entries`, and `history.tray_menu_entries`, the tray's **History** submenu, or `ocr-translate show-history <INDEX>` / `ocr-translate clear-history`.

## Limitations

- **Wayland only on Linux; no macOS**: X11 sessions and macOS are not supported.
- **No built-in global hotkey**: Wayland's `GlobalShortcuts` portal restricts global shortcuts to sandboxed (Flatpak/Snap) apps in practice, so desktop/compositor keybindings are required.
- **Windows tested in VM**: Windows builds have been verified end-to-end in a Windows 11 VM rather than physical hardware.
- **Unofficial `public` endpoints**: `public` translation modes can be rate-limited (DeepL's unofficial endpoint can return HTTP 429 aggressively) or break without notice; `private` mode with an official API key is more reliable.
- **Tesseract OCR accuracy**: small, anti-aliased, or low-contrast UI text may require adjusting `ocr.psm` or `ocr.preprocess`; vertical text requires a `_vert` model (e.g. `jpn_vert`) paired with `psm: 5` and is not auto-detected.
- **Live session concurrency**: Live Region Translate and Live Clipboard Translate cannot run simultaneously.

## FAQ

**Why no global hotkey?**
Wayland's `org.freedesktop.portal.GlobalShortcuts` portal only grants shortcuts to Flatpak/Snap-sandboxed apps in practice—a plain binary receives `NotAllowed: An app id is required`. Binding `ocr-translate capture` in your desktop environment or compositor goes through the compositor's own shortcut system directly.

**Why is Live Region Translate / `watch-region` different on Windows vs Linux?**
Linux uses the `org.freedesktop.portal.ScreenCast` portal with PipeWire (requiring a screen/window picker), whereas Windows uses `xcap`'s DXGI Desktop Duplication API without a picker dialog.

**Does capture work on X11?**
No—Linux support targets Wayland only. XWayland is used internally to query cursor position and monitor geometry (except on Hyprland, which uses `hyprctl` when `HYPRLAND_INSTANCE_SIGNATURE` is set), not to support X11 desktop sessions.

**Which provider actually translated my text?**
The popup displays `via <provider>` below the translated text, so you can see whether `active_provider` or one of your `fallback_providers` handled the request.

**(Windows) Where do I find logs if something goes wrong?**
Logs are written to `%APPDATA%\ocr-translation\ocr-translate.log` (the Windows binary has no console window). On Linux, logs go to the terminal.

**A window opened at the wrong size.**
Window sizes are clamped slightly below your monitor's exact resolution to avoid a Wayland/KWin bug where windows matching the monitor's exact dimensions collapse to a tiny fallback size.

**The `external` capture backend says "cancelled" even though I selected a region.**
The `external` backend detects a new capture by comparing the clipboard image against the previous clipboard contents, so capturing identical pixels twice in a row reads as cancelled.

**(Windows) A window fails to open with `egui_glow: OpenGL: egui_glow requires opengl 2.0+`.**
Your display driver does not expose hardware OpenGL 2.0+ (common in VMs or remote desktop sessions without GPU passthrough). Download a prebuilt software OpenGL implementation (such as `pal1000/mesa-dist-win`) and place `opengl32.dll` and `libgallium_wgl.dll` in the same folder as `ocr-translate.exe`.

## License

MIT — see [LICENSE](LICENSE).

---

### Notes

Built and maintained with the help of AI.
