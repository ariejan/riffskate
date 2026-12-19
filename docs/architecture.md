# Architecture

The native executable owns the CLI, window, asynchronous loading and transport commands.
Inspection exits before opening a window or device. The feedpak crate resolves only
manifest references and converts wire fields to song values. Audio accepts encoded
bytes and prepares immutable stereo frames at device rate before starting output.
The renderer accepts a song, arrangement and absolute playback position. It has no
device dependency. These three libraries depend inward on song, which uses only std.

All charts share seconds from audio zero. String indices run low to high regardless
of display order. A chord owns its simultaneous fingerings. UI settings belong to
the app and never change chart timestamps or playback rate.
