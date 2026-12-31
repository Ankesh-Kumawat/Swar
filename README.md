# Swar

<p align="center">
  <img src="assets/swar.png" alt="Swar Logo" width="96" style="border-radius:20px">
</p>

**Fast, 100% offline speech-to-text dictation for Windows.** Speak in Hindi, English, or 90+ language modes and type directly into any Windows app—no cloud, no API keys, no account required. Hold **Alt + Q** for a live floating preview, then release to insert the finished text.

![The Swar desktop app with Hindi and English auto-detection](docs/dictation.png)

<p align="center">
  <img src="docs/overlay.png" alt="Floating preview with a Hindi and English example" width="516">
</p>

New to the project? [Build the Windows app](#build-and-verify) from a Git clone with submodules.

## Start dictating

Open **Swar.exe**. Windows needs the WebView2 runtime, an available microphone and permission for desktop apps to use it. Keep the **tinyasr/models** folder with the app. A portable build uses a **models** folder beside the executable. The app loads compressed model files locally. It needs no Python installation, account, API key or internet connection for dictation.

| Control | What it does |
| --- | --- |
| Hold **Alt + Q** in a text field | Release as you finish speaking. The mic stays on for another half second to catch your last word. Keep the destination focused until typing finishes. |
| **Alt + L** | Cycle between Auto and the starred modes, initially English and Hindi + English. |
| **Start dictation** in Swar | Click once to start, again to finish. Edit and copy the transcript from Swar. |
| **Esc** with modifiers released | Cancel during recording or recognition if Windows grants the shortcut. Swar also has a cancel button. |
| Close the window | Keep Swar in the tray. Click its icon to reopen, or right-click for actions and Quit. |

In **Settings → Keyboard**, click a shortcut and press a new combination. Use Alt or Ctrl with a letter, digit or Space, optionally adding Shift. Function keys are optional. Escape cancels shortcut editing. Click the × beside a shortcut to turn it off. If another app uses a combination, choose another one. Choose **Toggle** for hands-free dictation.

## Recognition

- **Auto · Favorites** chooses one spoken language per recording from your starred languages. Start with English and Hindi if you use both. **Auto · All languages** considers the wider catalog and needs more initial speech. Very short, noisy or synthetic clips can give the wrong result. Choosing the language yourself skips detection.
- **Hindi + English** can retain inline English words with Hindi in Devanagari. **Hindi · Devanagari** favors the Hindi script. Automatic selection cannot reliably distinguish writing systems. Choose the desired variant manually for consistent spelling.
- The catalog contains 94 language, script and dialect modes from 37 packs. The first two favorites are warmed for automatic mode. The most recent two packs stay in memory. Other packs load on demand.
- Hold the shortcut again during that half second to continue the same recording. Toggle mode and the Stop button end capture immediately. Each recording is limited to 15 minutes.
- The floating preview shows provisional text that can change. It stays visible through recognition and typing, then shows the final text for about two seconds. Low CPU mode reduces the frequency of intermediate refinements.
- **Dictionary** accepts up to 64 short speech hints. The recognizer can ignore hints it cannot encode. **Snippets** expand whole spoken phrases in the final text. For example, a phrase like “project name” can expand to “AniPlix”. Clean English removes common fillers. Casual style lowercases the transcript and drops its final period. These are local formatting rules.

## Text and privacy

Swar streams 16 kHz mono microphone data to TinyASR in memory. The app does not save audio. Automatic insertion uses Windows Unicode keyboard input and leaves the clipboard alone. Only the Copy buttons replace clipboard contents. Automatic insertion collapses whitespace and line breaks into spaces to avoid pressing Enter. Copy from Swar to preserve paragraphs.

Swar compares the foreground window and focused Windows control before insertion. A browser can reuse a single Windows control across fields. Keep the intended field selected until insertion finishes. Elevated apps and some editors can reject simulated input. If that happens, copy the result from Swar or turn off **Type into other apps**.

Settings, dictionary entries and snippets are stored as plain JSON in `%LOCALAPPDATA%\Swar\settings.json`. If you used an earlier build, Swar reuses its existing profile when there is no new profile yet. Quit the old build from the tray first to free the shortcuts.

History defaults to this session only. Optional saved history keeps up to 100 transcripts in `history.json` in the same directory. Turning off saved history deletes that file. History and the editable transcript are separate. Clearing one leaves the other intact.

## Build & Run

Use Windows x64 with Git, Rust, MSVC build tools, the Windows SDK, and WebView2.

```powershell
git clone https://github.com/Ankesh-Kumawat/Swar.git
Set-Location Swar
cargo build --release
```

### Build Windows Installer (`.exe`)
1. Install [Inno Setup 6](https://jrsoftware.org/isdl.php).
2. Run `cargo build --release`.
3. Compile `installer.iss` in Inno Setup to generate `dist/SwarSetup-0.1.0.exe`.

> **Note:** Speech models (~1.3 GB) are stored in `tinyasr/models/` and excluded from Git. Keep the `tinyasr/models` folder beside the executable (or in a `models` folder for portable builds).

## Contributing & License

Swar is open source under the [MIT License](LICENSE). Check the **Planned** tab inside the app for upcoming features (auto-downloading models, custom hotkeys, GPU/DirectML acceleration, audio device selector) and feel free to open an issue or pull request!

The build script places Swar.exe in the project root. It also runs a hidden startup check that verifies both WebView2 windows and the Windows hotkey message route without opening the mic or sending keys. Use `.\Build.ps1 -Portable` to copy the executable, model files and TinyASR notices into `dist\Swar` for a local portable build. The model files take about 1.3 GB.

For optional speech and browser tests, install Python with NumPy, FFmpeg, Playwright Chromium and the test-only local Hindi Piper voice. These preparation commands require network access. Windows speech synthesis provides the English sample.

```powershell
python -m pip install --target target/test-tools piper-tts==1.9.3
python -m pip install playwright
python -m playwright install chromium
$env:PYTHONPATH = (Resolve-Path target/test-tools).Path
New-Item -ItemType Directory -Path target/testdata -Force
python -m piper_tts.download_voices --download-dir target/testdata hi_IN-priyamvada-medium
.\tests\Verify.ps1 -Speech -UI
```

The extended suite checks the bundled model catalog, English and Hindi live and final recognition, silence, shortcut rebinding, formatting, Unicode event construction and UI interactions. Browser tests supply simulated UI events and save screenshots to `previews`. The tests do not record a physical mic or type into another application.

TinyASR and its models come from the pinned [TinyASR project](https://github.com/dkaraush/tinyasr/tree/c2e03f26442ab2e4b9e14c3919a85eede2f86d84). See its [Apache 2.0 license](https://github.com/dkaraush/tinyasr/blob/c2e03f26442ab2e4b9e14c3919a85eede2f86d84/LICENSE) and attribution notes. Voice activity detection uses Silero VAD. The Windows shell embeds the local HTML, CSS, JavaScript and WebGL artwork at compile time.
