# Package reader

Target [Feedpak 1.19.0](reference/spec/feedpak-v1.md) and the
[legacy Sloppak developer guide](https://github.com/JayMan8-1/slopsmith/blob/main/docs/sloppak-spec.md).
The reader was written independently from these documents. It accepts major 1,
including absent version as 1.0.0. Both extensions and directories use manifest.yaml.
JSONC allows comments only. The first fretted chart supplies beats and sections
unless the manifest names a v1 song timeline. Notes use zero-based low-to-high
strings and seconds. Chord children inherit the chord time.
Chord names come from the referenced template's `displayName`, falling back
to `name`. Named handshape spans use the same template lookup.
Hand-position anchors are sorted by time. Their first fret is at least one,
and a missing or nonpositive width defaults to four frets.

Manifest tuning, cents and capo win over chart fields. Instrument type wins over
bass name/id and short tuning heuristics. FeedForge exports that use `lead` or
`rhythm` as the manifest type load as guitar parts. Multiple arrangements of
the same type retain their separate IDs. For legacy packages and bass parts
inferred from the arrangement name or id, six slots with two trailing zeros and
no notes or chord notes on the last two strings imply four strings. Extended pitch
labels assume low B on five-string bass and seven-string guitar, high C added for
six-string bass, low F# added for eight-string guitar. Raw offsets remain inspectable.

Stem codec overrides suffix. Default flags accept YAML booleans and on/off,
yes/no, true/false strings. Absent flags are off. Enabled parts suppress full.
The app reads without extraction or rewriting. Fretted bend tails use the peak
`bn` and intent `bt`. Timestamped bend curves `bnv` stay in the source package,
along with difficulty levels, voicing and fingering details, song-level harmony,
alternate lyric tracks and rigs. Riffskate also
accepts an optional boolean `ghost` on fretted notes and chord members as a
local extension. It defaults to false. The string and fret-hand mute flags
continue to indicate muted notes independently.
This is a playback subset, not a schema validator.

Limits include classic ZIP up to 512 MiB, 4096 entries, 1 MiB index, 256 KiB manifest,
12 MiB per chart, 32 MiB total chart input, 64 stems, 192 MiB per audio file.
Only stored and deflated entries are supported. Paths must be relative POSIX names.
Directory reads require regular files resolving under the root. Keep directories
stable while reading them (concurrent replacement can race canonicalization).

Practice reads the optional manifest `lyrics` file (up to 2 MiB), falling
back to the first original in `lyric_tracks` when the pointer is absent.
The flat JSON array uses seconds for onset `t` and duration `d`. A trailing
`-` on syllable text `w` joins the next syllable and `+` ends a line.
The loader sorts by onset and keeps equal-time entries in source order.
