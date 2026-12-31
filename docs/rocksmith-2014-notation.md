# Rocksmith 2014 notation comparison

Ubisoft’s [Notehead and Tail Guide](https://static2.cdn.ubi.com/ncsa/rocksmith/website/guides/Notehead-tail%20guide.pdf)
is the baseline for guitar and bass. Page numbers below refer to that guide.
This review covers what a player can read during playback. It excludes scoring,
technique detection and chart authoring. It compares the source at `5b46a08`
with the published illustrations. No personal charts were tested.

## What players can see

| Page | RS2014 notation | Riffskate |
| --- | --- | --- |
| 1, 3 | Fretted and open notes, sustain | Both views show the onset and duration. Open strings have a wide bar in 3D. |
| 1 | Hammer-on and pull-off | Both views use H and P when space permits. The chart must mark the receiving note with `ho` or `po`. |
| 1 | Accent, palm mute, fret-hand mute | Accent outline or stripe, PM or m for palm mute. Fret-hand mute shares × with generic mute. |
| 1, 2 | Natural and pinch harmonics, tap, bass slap and pop | Distinct cues in both views. Tab uses NH, PH, T, S and pop. |
| 2, 4 | Double stop, chord, chord sustain and chord slide | Simultaneous chord members can each sustain or slide. 3D groups them in a frame. |
| 2 | Repeated chord strum, palm-muted and fret-hand-muted repeats | Full notes and their mutes can appear. No shorthand for repeating the previous shape. |
| 2 | Arpeggio | Individual notes and a named hold can appear. No dedicated arpeggio shape showing what to fret before picking the first note. |
| 3 | Pitched and unpitched slides | Tab uses solid and dashed slopes with fret labels. 3D moves both to a target fret with the same trail and slash badge. |
| 3 | Half-step, whole-step and larger bends, pre-bends and compound bends | Tab shows semitones and approximate shapes, including release and round trip. 3D uses an up arrow for every bend. Neither view follows exact bend timing. |
| 3, 4 | Vibrato and tremolo picking | Symbols only. The sustain itself does not show the oscillation or repeated picking. |
| 4 | Tremolo slide and tremolo bend | The flags can coexist. Tab can combine labels with a shaped tail. In 3D the tremolo badge can displace the slide or bend cue. |
| 4 | Oblique bend | One chord member can bend while another holds steady. Tab can draw that difference. 3D has no bend contour on the affected string. |

## Why a technique can look absent

[3D badges](../crates/renderer/src/stage/gem.rs) disappear below 14 logical
points of note height. Above that threshold only the first eligible badge
appears. [3D tails](../crates/renderer/src/stage.rs) show fret movement for
slides but otherwise give little technique information. [Tab](../crates/renderer/src/highway.rs)
drops a whole label if it would collide or overflow. Hovering shows the
imported techniques in either view.

## Suggested order of work

1. Make H and P legible at playing distance. Distinguish slide trails and
   draw bend direction, amount and release on the affected string. Give
   tremolo and vibrato their own tail patterns so a badge can remain visible.
2. Preserve timed bend points (`bnv`) alongside the existing peak and intent.
   Test two bends with equal peaks and different release times.
3. Preserve arpeggio markers (`arp`) and template frets and fingers for shape
   previews. Use chord density (`hd`) as a hint for repeat shorthand. Check
   the actual voicing and mute state before hiding any notes.

The [Feedpak specification](reference/spec/feedpak-v1.md) defines these fields
in sections 6.2–6.6. The [reader](../crates/feedpak/src/wire.rs) currently
discards them when building the [song model](../crates/song/src/lib.rs).
