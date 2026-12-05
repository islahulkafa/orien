# Orien user guides

These task-oriented guides cover configuring bit-accurate output, running loudness analysis, managing playlists, and editing audio file tags.

## Configure WASAPI Exclusive output

Use WASAPI Exclusive mode to bypass the Windows audio mixer and match your DAC's native sample rate.

1. Open **Settings** from the sidebar or press `Ctrl+,`.
2. Under **Audio Engine**, select your target hardware device in **Output Device**.
3. Set **Output Mode** to **WASAPI Exclusive**.
4. Click the signal-path badge in the transport bar to confirm the resampler reports **Bypassed (Bit-Matched)** when source and device sample rates match.

> [!NOTE]
> If another application holds exclusive control of the selected audio device, Orien logs a warning and falls back to **Shared** mode automatically.

## Analyze EBU R128 loudness

Orien measures integrated loudness (`-18 LUFS` ReplayGain 2.0 reference) and sample peak in pure Rust using ITU-R BS.1770-4 K-weighting and gating blocks.

1. Open **Settings** and scroll to **Audio Engine**.
2. Choose **Track** or **Album** under **ReplayGain Mode**.
3. Click **Analyze Missing Loudness** to scan untagged tracks in parallel across CPU cores.
4. To re-analyze a single track, right-click it in any track list and select **Analyze Loudness**.

Computed values are saved in SQLite without modifying your audio files unless you explicitly embed them from **Properties / Edit Tags...**.

## Manage playlists and M3U8 files

Playlists support manual drag-and-drop ordering, duplicate tracks, and portable `.m3u8` interoperability.

- **Create a playlist**: Click `+` in the **Playlists** sidebar header, or click the playlist icon in the **Queue** drawer to save the active queue.
- **Add tracks or albums**: Right-click any track and choose **Add to Playlist...**, or click **Add to Playlist** on an Album Detail page.
- **Reorder tracks**: Open a playlist and drag rows to their target position.
- **Import `.m3u` / `.m3u8`**: Click the import icon in the **Playlists** sidebar header, or open/drop an `.m3u8` file on Orien. Missing files are skipped while valid unindexed audio files on disk are probed into your library.
- **Export `.m3u8`**: Open a playlist and click the export icon in the header to write an `#EXTM3U` file using portable relative paths when on the same drive.

## Edit metadata tags and cover artwork

Modify embedded tags and cover art on single tracks or entire albums via `lofty`.

1. Right-click a track and select **Properties / Edit Tags...** (or click **Edit Tags** on an Album Detail page for batch edits).
2. In **Tags & Artwork**, edit fields or click **Replace...** / **Remove** under **Cover Artwork**.
3. Switch to **Stream Info** on a single track to inspect sample rate, bit depth, file size, and ReplayGain values, or click **Write ReplayGain to File** to embed computed gains into the file tags.
4. Click **Save Tags**.

> [!IMPORTANT]
> If you edit a track that is currently loaded or playing, Orien briefly stops the decoder to release the Windows file handle, saves the tags, and resumes playback at the same position.

## Use A-B waveform loops and the sleep timer

- **A-B Loop**: Press `L` (or click the **A-B** button in the transport bar) once to mark point **A**, a second time to mark point **B** and start looping, and a third time to clear the loop. Switching tracks clears active loop markers automatically.
- **Sleep Timer**: Click the timer icon in the transport bar to choose `15m`, `30m`, `45m`, `60m`, or **End of Current Track**. Timed countdowns fade audio smoothly over the final 10 seconds before pausing without altering your saved volume.
