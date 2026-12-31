# Changelog

## [Unreleased]

## [0.2.7] - 2026-12-31

### Fixed
- Rona sometimes staying in Alt+Tab after it was closed on Windows.

## [0.2.6] - 2026-12-25

### Added
- Process priority (Settings > Video, Windows only). Rona starts at above normal by default, which fixes video lagging when Rona isn't focused and the CPU is busy. Changing it needs a restart.

## [0.2.5] - 2026-12-23

### Added
- Log playback performance (Settings > Interface), off by default. It logs how long frames take to draw, late frames, the screen in use and, on Windows, which programs use the GPU, to help track down lag.

## [0.2.4] - 2026-12-01

### Changed
- Updates for your system no longer wait for the builds of other systems.

## [0.2.3] - 2026-12-01

### Fixed
- Fullscreen flickering in windows.

## [0.2.2] - 2026-11-28

### Added
- Make fullscreen 1 px larger than the screen (Settings > Interface), off by default. Try it if fullscreen gets stuck on the video while clicks and keys go to other programs.
- The log records window focus, which program is in front, mouse presses and times the UI stops responding, to help track down fullscreen freezes.

### Fixed
- The log's first lines showed the mpv version as "mpv mpv v0.42.0".

## [0.2.1] - 2026-11-27

### Added
- Reduce noise (Settings > Video), off by default. Light, Medium or Strong calms the shimmering in still areas of low bitrate video.

## [0.2.0] - 2026-11-27

### Added
- Plugins. Install a `.rp` file by opening it, dropping it on the window or from Settings > Plugins. Plugins can add buttons, a side panel, menu entries and keys, control playback and the playlist, run programs you allow, and take commands from other programs on your computer. Every permission is a switch you can turn off at any time. The SDK for Rust and TypeScript is in `plugin-sdk`.

### Fixed
- In fullscreen, the hidden title bar and control bar covered the top and bottom of an open side panel, so you couldn't click there.

## [0.1.7] - 2026-11-25

### Added
- Re-encoded recordings have a rate control choice: Variable (the default), Average, Constant or Constrained. Variable and Constrained take a quality, High, Medium, Low or a custom CRF. Opus audio follows the choice. AAC keeps its fixed bitrate.
- Re-encoding can use the GPU's encoder (NVIDIA, AMD or Intel). The Encoder list shows the ones that work on your machine. AMD can't do Constrained.
- Playlist files (`.rl`). They list files and links, with a title, cover and description, and for series the season and episode of each video. Entries can have a thumbnail, a part to play, ranges to skip (like an opening), extra subtitles, preferred languages, a volume change, mirror links and web headers. Sections like seasons or discs fold in the panel, and a section can include another playlist file.
- Open a playlist file like any other file, from a link, or pass its whole JSON text as an argument.
- Save the open list as a playlist file from the new ⋯ menu in the playlist panel or with Ctrl+S, and edit the playlist and each entry from there. Changes stay unsaved until you press Save, unless you turn on "Save changes automatically". Rona asks before closing or opening something else over unsaved changes.
- Missing files show in the playlist, and Find file points them at their new place. Rona then looks for the others in the same folder.
- Export the playlist as M3U, and add files or links to the open playlist.
- The installer makes Rona the app for `.rl` files, so they open with a double-click. Installing on Linux from `share` (or Nix) registers the file type too.

### Changed
- Re-encoding runs while you record instead of after Stop, so the file is ready right after. Seeking back during a recording makes it encode the range again at Stop. Turn off "Encode during playback" to encode after Stop.
- The recorder opens in re-encode mode.
- Playlist rows show how long each file is once it has played.
- Alt+F4 saves the resume position and window place like the close button does.

## [0.1.6] - 2026-11-23
- Seek is now exact with an option for keyframe seek.

## [0.1.5] - 2026-11-22

### Fixed
- Copy mode recordings of MKV and WebM files had blocky patches all over the picture, because mpv's recorder dropped frames from them. Rona now cuts these files itself. Subtitle fonts are kept, and a subtitle line that's already showing when you press Start is in the recording too. Chapters and tags aren't copied. The recorder shows a percentage while saving.

## [0.1.4] - 2026-11-21

### Added
- The recorder opens in a window of its own by default, which stays above the player and can be moved anywhere. "Recorder opens as" under Interface in Settings switches it back to a sidebar.
- Rona keeps a log of what it and mpv do, one file per day, in `%LOCALAPPDATA%\rona\logs` on Windows and `~/.local/state/rona/logs` on Linux. Files older than a week are deleted.

### Fixed
- Subtitles stay on the picture while the playlist or recorder panel is open, instead of moving down into the black bars that the narrower video area adds.

## [0.1.3] - 2026-11-20

### Changed
- The mouse cursor now also hides over a playing video in a normal window, not only in fullscreen.

### Fixed
- The mouse cursor over the video hides reliably once the mouse stops moving, also while another window has focus. Before, it often stayed visible until the mouse moved again.

## [0.1.2] - 2026-11-17

### Added
- Shuffle and repeat for playlists, in the playlist panel and the audio view. Shuffle picks a random play order without rearranging the list, and repeat plays the playlist once more or forever. Both are remembered separately for audio and video playlists.
- Audio files show their cover and artist in the playlist, also in playlists that mix audio and video.
- Playlist entries can be dragged into a new order, removed, played next or moved to the top or bottom from a right-click menu. A removal can be undone from the message that follows it or with Ctrl+Z.
- The audio view has a new look: a background in the cover's colors, the cover beside the details on wide windows, rounded corners, the track number, format tags such as bit depth and sample rate, the playing time and what plays next. Files without tags show their type and size.
- Theme page in Settings with theme profiles. A profile can change every color, the bar heights and the animation timings, and any value can be reverted to the default on its own. Colors have a picker with transparency, and the color field also takes pasted `rgb()`, `hsl()` and short hex colors. The default theme can't be changed, a new profile starts as a copy of the one shown. Profiles are saved as files in the `themes` folder next to `settings.conf`.
- V hides or shows subtitles without turning the track off. It can be changed under Shortcuts in Settings. "Show hidden subtitles again on the next file" (Subtitles settings, on by default) decides whether they stay hidden when the next file starts.

### Changed
- The start screen, loading and error screens and the audio view use a dark gray background instead of black, which is easier on the eyes and shows dark details. Only the bars around a playing video stay black.
- The remembered volume levels and the window's place and size are saved to `state.conf` instead of `settings.conf`, so the settings file only changes when you change a setting. Values saved by earlier versions carry over.

### Fixed
- "Connection lost" no longer pops up during playback of a link that plays fine. When the server drops the connection while the buffer is full, Rona reconnects right away and only shows the message if playback has to wait. It also keeps trying instead of stopping after three attempts.
- After a long stretch without downloading, "No data for N s" no longer counts that time and shows up right away on a seek.
- A file you open now starts playing, even if the previous one was paused or the file was paused when you last left it.

## [0.1.1] - 2026-11-17

### Added
- On Windows the installer registers Rona as a video and audio player. It shows up under Open with and in Settings > Apps > Default apps, without taking any file type from the app that has it, and uninstalling removes it again.
- "Resume audio where I left off" setting, off by default. Resuming audio and video are now separate options, and audio starts from the beginning unless this one is on.
- `--new-instance` starts a separate window even while Rona is already open.

### Changed
- The volume you set in the player is remembered, one level for audio files and one for videos, and each file starts at its kind's level. This replaces the Start volume setting, and a saved start volume becomes the starting level for both.
- Opening a file while Rona is running plays it in the open window instead of starting a second one. Files opened together, like a selection in Explorer, become one playlist.
- When some of the files or links you open can't be played, a message says how many were skipped.

### Fixed
- Clicking the playing file in the playlist no longer restarts it.
- An audio file's cover no longer flashes at full size before shrinking to its place.
- Moving from one audio file to the next updates the cover and tags in place instead of blanking the view for a moment. Tags and covers of the files around the current one are read ahead, so the next file's info shows the moment it starts.
- Dragging files onto the window plays them again.
- Ctrl+V plays files copied in Explorer or a file manager, not only copied paths and links.
- Several files on the command line all go into the playlist, not just the first. Links given together with files are no longer dropped.
- A path that isn't valid Unicode no longer crashes Rona at startup. It shows File not found instead, since mpv only takes UTF-8 paths.

## [0.1.0] - 2026-11-17

- Initial Release