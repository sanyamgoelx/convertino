<img src="assets/app-icon.png" width="96" height="96" alt="Convertino icon">

# Convertino

Convert any file without leaving Explorer or Finder. **Hold Alt and right-click a
file**, pick a format on the radial wheel, and the converted file appears next to
the original. Everything runs offline, on Windows and macOS.

## How to use it

| | Windows | Mac |
|---|---|---|
| **Default: Alt+right-click** | Hold **Alt** and right-click a file in File Explorer or on the desktop | Hold **⌥ Option** (the Alt key) and right-click a file in Finder |
| Keyboard shortcut (optional) | Select files, press **Ctrl+Alt+C** | Select files, press **⌃⌥C** |
| **A whole folder** | Alt+right-click a folder, or empty space inside one | ⌥ Option+right-click a folder, or empty space in a Finder window |

Alt+right-click is the easiest way and works right after you install (on a Mac,
after allowing Accessibility once): nothing to set up,
no shortcut to remember. The wheel opens at your pointer, on the file you clicked
(or on all selected files if you click one of them). If you'd rather use the
keyboard, the shortcut is there too; change it to anything you like in
**Settings › General**.

## What it converts

- **Pictures** (JPG, PNG, WebP, AVIF, HEIC, TIFF, GIF, BMP, SVG, …) to JPG, PNG, WebP, AVIF,
  ICO or PDF, and Crop (below); camera RAW has its own wheel (below).
- **Audio** (MP3, WAV, FLAC, AAC, OGG, Opus, M4A, …) to MP3, WAV, FLAC, AAC, OGG, Opus or M4A, and Trim.
- **Video** (MP4, MOV, MKV, WebM, AVI, …) to MP4, WebM, GIF, MP3, 720p or still frames,
  without its sound, and Trim & crop.
- **PDFs** to JPG, PNG, WebP or text; split, merge, and edit (below).
- **Documents** (Word, PowerPoint, Excel, OpenDocument, RTF, Markdown, HTML) to PDF, DOCX,
  ODT, HTML, Markdown or text. No Microsoft Office needed.
- **Data** (CSV, TSV, JSON, YAML, XML) to Excel, CSV, JSON, YAML or TSV.
- **Archives** (ZIP, 7z, RAR, TAR, …): extract, or pack into ZIP, 7z or TAR.GZ.
- **Fonts** (TTF, OTF, WOFF, WOFF2) to WOFF2 or WOFF for websites and Shopify themes, and
  web fonts back to the TTF or OTF inside.
- **Compress to a size:** pick a size (say 25 MB for an email) and Convertino makes the file fit.

A progress ring shows at the pointer, and every conversion can be undone. Shift+click a
format on the wheel to set options for that one conversion.

## Smart actions

Convertino looks at what a file really is before the wheel opens. When it recognises
something it can finish in one click, the **first slot** (tinted, key 1, or just press
Enter) does it, and its hint says exactly what will happen:

- **Install fonts** from a zip (or loose font files): straight into the fonts folder,
  nothing unzipped next to the zip. Just you (no admin prompt) or everyone on the PC;
  OTF or TTF when a pack has both; fonts already installed, duplicates and web fonts are
  left out and counted. Undo uninstalls them.
- **Extract**: a zip holding one folder becomes that folder (no `Kit\Kit`), one file
  comes out alone; **Extract all** unpacks zips inside zips; **Join and extract** an
  archive in parts (`.zip.001`, `.part1.rar`) from any part, and says which part is missing.
- **Fix name**: a `.jpg` that's really a WebP (or a download with no extension) gets the
  right extension; the rest of the wheel treats it as what it is.
- **Extract media** from Word, PowerPoint and Excel files, **Extract images** from PDFs
  (as stored, a JPG stays a JPG), **Fix for Excel** (CSVs with ₹ or हिन्दी, or
  semicolons), **Split sound** (game and mic tracks of a recording as WAVs, or one mixed
  copy), **Save subtitles** from a video as SRT.
- **Install LUTs** into Premiere Pro's Lumetri looks, and **Install for After Effects**
  (presets into User Presets, panels into ScriptUI Panels).

Shift+click the smart slot for its options. On the command line: `--to fonts`,
`extract-all`, `join`, `fix-name`, `media`, `images`, `excel`, `split-sound`,
`subtitles`, `luts`, `ae`. AI apps can use the ones that make files, not the installs.

## Folders

Alt+right-click a folder (or empty space inside it) and the wheel offers what fits
what's in it:

- **Compress all** (pictures, videos, PDFs and audio, each the smallest that still looks
  the same), **All → MP4 / JPG / MP3 / …** for each kind of file found (only the files
  that need it), **Audio only** (MP3 from every video), **Normalize all**, **Remove GPS**.
- **Join clips** into one video (without re-encoding when every clip matches, otherwise
  matched to the first), **Join audio**, **Photos → PDF**, **Merge PDFs**, **One
  spreadsheet** (a sheet per CSV file), all in name order (2 before 10).
- **Sequence → video / GIF**: numbered frames (`render_0001.png …`) into MP4, H.265,
  ProRes, WebM (keeps transparency) or GIF; a missing frame holds the one before it.
- **Extract all** archives, **Zip** the folder (ZIP, 7Z or TAR.GZ, a password, pieces),
  and **Fit to size**: a compressed copy of the folder, one zip, or an untouched zip in
  pieces, that fits the size you pick.
- **Watch this folder…**: new files there are converted on their own (Settings ›
  Watched folders), for example OBS recordings compressed once recording ends.

Results go in a new folder next to it (`Clips (compressed)`, same subfolders inside), or
Shift+click for next to each original or replacing the originals (they move to a
"Convertino originals" folder next to it once the new copy checks out; Undo puts them
back, and you delete that folder when you're happy). Files done in an earlier run are
skipped. Hidden and system files are left alone, and every file is accounted for: the
corner card's **Details** lists each one and what happened to it. **Stop after this
file** finishes the file in progress; **Carry on** does the rest later.

## Several files at once

Select several files and Alt+right-click them: next to their formats the wheel offers
what makes one result from all of them, the same as on a folder:

- **Zip** them (ZIP, 7Z or TAR.GZ, a password, pieces), named after the first file and
  saved next to them. Works for any kind of file, also ones Convertino can't convert,
  and a selected folder goes in whole.
- **Join clips**, **Join audio**, **One spreadsheet** and **Sequence → video** when the
  files fit, and **Fit to size** (compressed copies, one zip, or a zip in pieces).

## Trim and Crop

**Trim & crop** on a video, or **Trim** on a sound file, opens a window with the file on a timeline: drag the
edges of a part, or play and press I and O. Press N for another part; each part is saved as
its own file ("clip - 1.mp4"), or all of them joined into one. **Cut out parts** flips it:
the marked parts are removed and the rest is joined. **Crop** (video) cuts the same
rectangle out of every part, with 9:16, 1:1, 4:5 and 16:9 shapes for reels and posts. Drag
any side or corner; hold Ctrl (⌘ on a Mac) and the opposite side moves the same amount.
For an exact crop, click the size on it and type, or nudge it with Ctrl (⌘) and the arrow keys.
A sound file opens with the silence at its start and end already left out.

Saving is quick and leaves the picture untouched where it can: only the frames between a
cut and the nearest keyframe are re-encoded, the rest is copied. Crop or another format
re-encode; the window says which before you save. From the command line:
`convertino clip.mp4 --keep 0:05-0:20,1:10-end` or `--cut 0:30-0:45` (`--join`, `--crop`).

**Crop** on a picture or RAW photo opens the image editor with one crop over the whole
picture: drag an edge in, draw more crops (each its own file), or use 4 corners to
straighten something photographed at an angle. Turn and flip too.

## PDF editor

**Edit** on the PDF wheel opens an editor that saves a copy (the original is never changed):

- **Pages:** rearrange, rotate, delete, and add pages from another PDF.
- **Mark up:** text, highlight, draw, signature, pictures, and filling in forms.
- **Adjust:** straighten a photographed page by dragging its four corners onto the
  page's corners (like Corner Pin in After Effects), or let **Find edges** do it; then
  Enhance, Grayscale, Black & white or Invert, with brightness and contrast. Adjusted
  pages are saved as pictures (200 dpi, or 300 dpi for print).

## Settings

Click the tray icon (menu bar on a Mac) for Settings: the optional shortcut, the wheel's
order, quality, and the converters, which download the first time they're needed. On a
Mac, Settings walks you through the two permissions macOS needs.

Behind each quality preset (Smaller, Balanced, Best) is a **Tune** panel: how close the
result must look, the lowest quality allowed, PNG effort and removing a photo's GPS
location; for video, the codec (H.265, H.264 or AV1), the largest size and frame rate
Compress keeps, audio, graphics card or processor, and encoder effort; for PDFs, how
closely pages are checked. Each panel can test the preset on a file and open the result
in Compare, shows how recent compressions with it went, and presets can be exported to a
file and imported on another computer.

## Camera RAW photos

DNG, CR2/CR3, NEF, ARW, RAF, ORF, RW2, PEF, SRW and other camera RAW files get their
own wheel: JPG, PNG, TIFF (16-bit), AVIF, WebP, PDF, Compress (to a size) and
**Camera JPG**, the picture the camera stored inside the RAW (its own look, instant).
Photos are developed with the camera's white balance and turned the right way up;
the date, camera, lens, exposure and GPS are copied into the result.

## Command line

The installer adds a `convertino` command (Windows: open a new terminal after
installing; Mac: **Settings › AI & CLI › Install command…**).

```
convertino photo.CR3 --to jpg              convert (jpg, png, webp, mp3, mp4, pdf, docx, xlsx, …)
convertino *.wav --to mp3                  wildcards work in PowerShell and Command Prompt too
convertino video.mp4 --size 25MB           compress to a size (decimal units: 10MB = 10,000,000 bytes)
convertino a.jpg b.jpg --size 5MB --together
convertino report.docx --to pdf --out D:\Converted
convertino formats photo.CR3               what a file can become
convertino tools                           which converters are ready (tools install --all to fetch them now)
convertino "E:\Videos\Clips" --to compress   everything in a folder (also zip, join, merge-pdf, sequence, mp4, …)
convertino "E:\Videos\Clips" --size 4GB --as zip
```

Options: `--quality small|balanced|best` (as tuned in Settings), one-off preset changes
with `--look 91`, `--encoder gpu|cpu|auto`, `--max-res 1080`, `--max-fps 60` or
`--tune look=75,strip-gps,codec=h264,effort=slower`, presets from a file with
`--presets file.json`, `--json` (one JSON result for scripts),
`--quiet`. Results go next to the originals (or `--out`); originals are never changed
and existing files are never overwritten. Exit codes: 0 done, 1 some files failed,
2 the command was wrong, 130 cancelled with Ctrl+C.

Folders take `--into new|beside|replace`, `--no-subfolders`, `--redo-done`,
`--as folder|zip|parts` (with `--size`), `--order name|date`, `--fps`, `--format
mp4|h265|prores|webm|gif`, `--sound`, `--stop-at-gaps`, `--password` and `--parts`
(see `convertino --help`); `--json` lists every file and what happened to it.

## AI apps (MCP)

Convertino is also an [MCP](https://modelcontextprotocol.io) server, so AI apps can
convert files for you ("turn these RAW photos into JPGs", "make this video fit in
25 MB"). In **Settings › AI & CLI**, click **Connect** next to Claude Desktop, Claude
Code or Cursor, then restart that app. For any other MCP app, **Copy setup** gives
the entry to paste:

```json
{ "mcpServers": { "convertino": { "command": "<path to convertino>", "args": ["mcp"] } } }
```

Tools: `list_conversions`, `convert`, `compress_to_size`, `converters_status`.
Same rules as the wheel (originals untouched, nothing overwritten); while an AI app
converts, the corner card shows which app asked, with Open folder and Undo. A switch
in Settings turns AI access off.

**No paths to type.** Two ways to give Claude your files:

- **Ask Claude on the wheel** (key **C**): Alt+right-click files (Option+right-click
  on a Mac) and click **Ask Claude** under the ring. A new Claude chat opens with
  the file paths written in and the cursor after them; say what you want ("make
  these JPGs under 1 MB each"). Claude Desktop runs Convertino on this computer.
  With Claude Code connected too, Shift+click offers a Claude Code session in the
  files' folder instead. The button only shows once Convertino is connected to Claude.
- **Connect a folder** to a Cowork task in Claude (+ Add folder) and ask about the
  files in it: "turn every RAW photo in here into a JPG". This needs Claude to be
  linked to your computer.

## Support

Convertino is free. If it saves you time, you can support its development through
**[GitHub Sponsors](https://github.com/sponsors/sanyamgoelx)** or, in India, UPI to
`sanyamgoel.pc@okicici` (both also in Settings › About).

## Download

Get the latest version from **[Releases](https://github.com/sanyamgoelx/convertino/releases/latest)**:

- Windows 10/11: `Convertino_…_x64-setup.exe`
- Mac with Apple silicon (M1 and later): `Convertino_…_aarch64.dmg`
- Mac with Intel: `Convertino_…_x64.dmg`

Installed copies update themselves (Settings › About). The first time, Windows may
show "Windows protected your PC": click **More info › Run anyway** (the installer
isn't code-signed yet; see `docs/SIGNING.md`).

## Making a release (maintainers)

1. Once: double-click **`more\release-setup.cmd`**. It makes the key that signs updates,
   stores it in `%USERPROFILE%\.convertino` (back that folder up), and gives it to
   GitHub as Actions secrets.
2. Each release: raise `version` in `src-tauri/tauri.conf.json` (and `package.json`,
   `src-tauri/Cargo.toml`), then double-click **`release.cmd`**. It pushes the code and
   the tag `v<version>`; GitHub builds Windows and both Macs and publishes the release
   with `latest.json` for the updater.

What has to pass before and after a release:

- **Before tagging:** `release.cmd` waits for the Build run of the commit it pushed and
  refuses to tag unless it passed. That run tests on Windows and Apple silicon (unit
  tests; real conversions with downloaded converters and public-domain RAW samples;
  the `convertino` command and its MCP server end to end), builds the installers, then
  **installs them** like a person would: Windows over the previous release, the
  command on PATH in a new terminal, conversions, the MCP server through the official
  MCP Inspector, then a clean uninstall; Mac from the .dmg, through a
  `/usr/local/bin` link, with the bundled converters.
- **Test releases first:** a version like `0.2.0-rc.1` is published as a pre-release.
  Installed copies and the Download link follow "latest", which skips pre-releases.
- **After publishing:** the "Release check" run downloads the published files and
  installs them again on Windows and both Macs, and checks that every file in
  `latest.json` downloads and its signature verifies with the updater key.

## Try the spike

1. Run the app (see below).
2. Select one or more files in File Explorer, on the desktop, or in Finder.
3. Press **Ctrl+Alt+C** on Windows or **⌃⌥C** (Control+Option+C) on Mac.
4. Pick a format on the wheel. Settings and the activity log (every path read and
   every pick) are on the tray or menu-bar icon; quit from there too.

On Mac, the first press asks for permission to control Finder. Click **OK**.

## Set up on Windows (one time)

Double-click **`setup-windows.cmd`**. It installs everything with winget (all free,
official sources), skipping anything you already have, then starts Convertino:

- Git
- Node.js LTS
- Visual Studio 2022 C++ Build Tools (the Rust compiler needs its linker; large download)
- Rust (MSVC toolchain)
- WebView2 runtime (already part of Windows 11)
- The converters, into `src-tauri/tools` (also on its own: `fetch-tools.cmd`): FFmpeg (LGPL build),
  ImageMagick, Poppler, Ghostscript, Pandoc, LibreOffice (no Microsoft Office needed) and 7-Zip.
  This uses the app's own downloader, the one that gets each converter on a friend's PC the first
  time a conversion needs it, and trims each to the files Convertino runs (about 1.1 GB for all
  seven, instead of 2.5 GB).

Windows asks for permission once, for the Build Tools. Click **Yes**.
Progress is written to `setup.log`, and the app's build output to `dev.log`.

After setup, start Convertino any time by double-clicking **`run-dev.cmd`**.
**`run-tests.cmd`** runs the tests, including real conversions with each tool (output in `logs\test.log`).
**`run-smoke.cmd`** converts every sample in `test-files` to every format its wheel offers, into
`test-files\results` (summary in `smoke-report.txt` there).

The first build takes a few minutes while Rust compiles everything; later runs are fast.
`npm run build` makes the installers in `src-tauri/target/release/bundle/`.

## Builds for Mac (and Windows) without a Mac

Every push to GitHub builds a Windows installer and two Mac `.dmg`s (Apple silicon
and Intel) for free; download them from the run's **Artifacts** section under
**Actions**. On Windows, double-click **`publish-github.cmd`** to push (the first
time it installs the GitHub CLI and asks you to sign in in the browser).
**`ci-log.cmd`** saves the logs of a failed build to `logs\ci.log`.

The Mac builds carry ImageMagick, Poppler and Ghostscript inside the app
(`ci/bundle-mac-tools.sh` makes them self-contained from Homebrew's builds), and
download FFmpeg, Pandoc, 7-Zip and LibreOffice the first time they're needed.
The Mac jobs then run the tests with real conversions.

### Installing on a Mac (for friends)

1. Open the `.dmg` for your Mac (Apple menu > About This Mac: "Apple M…" chip =
   Apple silicon, "Intel" = Intel) and drag Convertino to Applications.
2. Open it. macOS says it can't check the app: open **System Settings > Privacy &
   Security**, scroll down and click **Open Anyway** (once; it's free software
   without a paid Apple certificate).
3. Convertino's Settings opens at **Permissions**:
   - **Accessibility**: click *Open System Settings* and turn Convertino on. This is
     what makes Option-right-click work, the main way to use Convertino.
   - **Finder**: click *Allow* and then **OK**, so Convertino can see your selection.
4. Hold **Option** and right-click a file in Finder. (Or select files and press the
   optional shortcut, shown in Settings.)

After an update, macOS may ask for Accessibility again (the app's signature changes).

Needs macOS 14 or later on Apple silicon, macOS 15 or later on Intel (the bundled
converters come from Homebrew builds for those versions).

## Project layout

```
ui/                    window HTML, CSS, JS (shared by both OSes)
src-tauri/src/lib.rs   tray, hotkey, windows, Settings commands
src-tauri/src/settings.rs   settings.json (shortcut, wheel order, quality, save folder…)
src-tauri/src/install.rs    downloads and trims converters on first use
src-tauri/src/convert.rs    conversion plans (+ video.rs, data.rs, archive.rs)
src-tauri/src/selection/
  win.rs               reads the Explorer / desktop selection (Shell COM)
  mac.rs               reads the Finder selection (Apple Events)
src-tauri/src/mac.rs   Option-right-click (event tap) and the Mac permissions
ci/bundle-mac-tools.sh makes the Mac converters self-contained for the .dmg
.github/workflows/     free CI builds for Windows and macOS, Mac tests
```

## Third-party code

The PDF editor bundles PDF.js, pdf-lib, fontkit and three OFL fonts; see `ui/vendor/LICENSES.md`.

## Licence

GPL-3.0-or-later. See [LICENSE](LICENSE).


