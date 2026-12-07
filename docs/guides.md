# Orien user guides

These task-oriented guides cover configuring bit-accurate output, DAC diagnostics, parametric EQ, per-device profiles, playlist curation, tag editing, and synced lyrics.

## Configure WASAPI Exclusive, Resampler Quality, and DAC diagnostics

Use **WASAPI Exclusive** mode to bypass the Windows audio mixer and match your DAC's hardware capabilities.

1. Open **Settings -> Audio** (`Ctrl+,`).
2. Under **Output Device**, click **Probe DACs** (or inspect automatically probed rows) to see each device's Shared mix format, supported Exclusive sample rates (`44.1`–`384 kHz`), and maximum bit depth.
3. Choose **WASAPI Exclusive** under **Output Mode**.
4. Select your preferred **Output Buffer Latency** (`Low Latency` / `Balanced` / `High Stability`) and **Resampler Quality** (`Fast` / `Balanced` / `Reference`).
5. Click the signal-path badge in the transport bar to confirm **Bypassed (Bit-Matched)** on native rates or inspect active rate negotiation, dithering, and live Post-DSP metering.

> [!NOTE]
> If a DAC rejects a track's exact sample rate (for instance, `44.1 kHz` into a `48 / 96 kHz`-only TOSLINK endpoint), Orien picks an integer clock-family multiple or nearest supported Exclusive rate rather than dropping to the Windows Shared mixer. Shared fallback only triggers if the endpoint is busy or rejects all exclusive formats.

## Use Parametric / AutoEQ, BS2B Crossfeed, and Per-Device Profiles

1. Press `Ctrl+E` (or click the **EQ** button in the transport bar) to open the **Audio DSP** popover.
2. Choose **10-Band Graphic** or switch to **Parametric / AutoEQ** to import EqualizerAPO / AutoEQ `.txt` headphone correction files, edit individual bands (`PK`, `LSC`, `HSC`, `LP`, `HP`), and save named profiles.
3. Switch to the **Spatial / Output** tab inside the DSP popover (or **Settings -> Audio**) to enable Bauer **BS2B** headphone crossfeed, adjust L/R stereo balance, toggle Mono Downmix, or engage **Direct / Bypass All DSP**.
4. With **Per-Device Audio Profiles** enabled in **Settings -> Audio**, Orien remembers your volume, Output Mode, dithering, buffer latency, resampler quality, EQ/AutoEQ state, and DSP settings per device automatically across device switches and hotplugs. Unseen devices initialize at a safe `50%` volume cap with Shared output and flat DSP.

## Analyze EBU R128 loudness

Orien measures integrated loudness (`-18 LUFS` ReplayGain 2.0 reference) and sample peak in pure Rust using ITU-R BS.1770-4 K-weighting and gating blocks.

1. Open **Settings -> Audio** and choose **Track** or **Album** under **ReplayGain Mode**.
2. Click **Analyze Missing Loudness** to scan untagged tracks in parallel across CPU cores.
3. To analyze a track or multi-selection, right-click the selection and choose **Analyze Loudness**.

Computed values are stored in SQLite without altering your audio files unless you embed them from **Properties / Edit Tags...**.

## Browse folders, multi-select tracks, and drag to playlists or queue

- **Folder Browser**: Navigate physical folders using clickable header breadcrumbs, filter subfolders and tracks with `Ctrl+F`, or use **Play All** / **Play Next** / **Enqueue** (plus inline subfolder Play / Queue icons) to queue whole directory trees recursively.
- **Multi-Select**: Use `Click`, `Ctrl+Click`, `Shift+Click`, `Shift+Up` / `Shift+Down`, and `Ctrl+A` to select multiple tracks across any list. Use the slim action bar or right-click context menu for **Play Next**, **Add to Queue**, **Add to Playlist**, **Favorite**, **Batch Edit Tags**, or **Analyze Loudness**.
- **Drag-and-Drop & Queue Tools**: Drag any single row or multi-selection from a track table onto a **Sidebar** playlist or into an exact position inside the **Queue** drawer. Use the Queue drawer's action strip (`Shuffle Up Next`, `Dedupe`, `Clear Up Next`) or a playlist's **Deduplicate** button to keep queues tidy.
- **Playlists & M3U8**: Create playlists from `+` in the Sidebar, reorder rows by dragging, remove selected tracks with `Delete` / `Backspace`, and import/export portable `#EXTM3U` `.m3u8` files.

## Sync and customize lyrics

- **Live Timing Offset**: In **Now Playing**, use `-` / `+` (`±100 ms`, or hold `Shift` for `±500 ms`) in the Lyrics footer to nudge synced lyrics in real time. Offsets save automatically per track in SQLite; click the offset value to reset to `0.0s`.
- **Search LRCLIB**: Click **Search** in the Lyrics footer (even with automatic lookup off in Settings) to search LRCLIB by artist/title, inspect `Synced` / `Plain` / `Instrumental` badges and track duration delta, preview lines, and click **Apply**.
- **Import & Save `.lrc`**: Click **Import** to load any `.lrc` / `.txt` file, or **Save `.lrc`** to write a clean UTF-8 sidecar `.lrc` next to the audio file with your active timing offset baked into the timestamps.

## Edit metadata tags and cover artwork

Modify embedded tags and cover art on single tracks, multi-selections, or entire albums via `lofty`.

1. Right-click a track or selection and choose **Properties / Edit Tags...** (or click **Edit Tags** on an Album Detail page).
2. Edit shared tags (`Title`, `Artist`, `Album Artist`, `Album`, `Track #`, `Disc #`, `Year`, `Genre`), or use **Replace...** / **Remove** under **Cover Artwork** (`Ctrl+S` or click **Save Tags**). Preserved fields left untouched during batch edits are not overwritten.
3. On single tracks, open **Stream Info** to view codec details or click **Write ReplayGain to File**.

> [!IMPORTANT]
> When saving tags to the currently loaded or playing track, Orien temporarily pauses and releases the decoder file handle, writes tags atomically, and resumes at the same position.

## Use visualizers, A-B waveform loops, and the sleep timer

- **Visualizers & Metering**: In **Now Playing**, toggle between `Mirrored Bars`, `Smooth Wave`, and `Stereo Oscilloscope`, or toggle the **Meters** strip (`Peak-RMS`, `True Peak dBTP`, `Momentary LUFS`, and `Stereo Correlation`).
- **A-B Loop**: Press `L` (or click **A-B** in the transport bar) to set point **A**, set point **B**, and clear the loop.
- **Sleep Timer**: Click the timer icon in the transport bar to choose `15m`, `30m`, `45m`, `60m`, or **End of Current Track** with a 10-second non-destructive fade-out.
