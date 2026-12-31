# Riffskate

An offline guitar and bass practice player for local Feedpak and Sloppak songs.
Opening a song starts playback automatically. Press **Space** to pause or resume.
Practice opens in **3D Highway** by default. Press **V** to switch to **2D Tab**.
Riffskate remembers the last view you chose across songs and restarts.

Songs with timed lyrics show one line above the notes in both views.
Press **L** or click **Lyrics** to hide or show it for the current song.
The mint underline follows the current syllable. Only the primary track
is displayed. An unreadable lyric file won't prevent playback.

## Build and play

Use current stable Rust (edition 2024, tested with 1.100.1). On Debian or Ubuntu
install build-essential, pkg-config and libasound2-dev. Use Xcode Command Line
Tools on macOS and the MSVC C++ build tools and Windows SDK on Windows.

```sh
cargo build --release --locked
cargo run --release -- --bass /path/to/song.feedpak
target/release/riffskate --inspect docs/reference/examples/extended.feedpak
target/release/riffskate --lead docs/reference/examples/extended.feedpak
```

The example packages are upstream test fixtures with silent Ogg audio. Supply your
own appropriately licensed songs for practice. The first build fetches Rust crates.
Playback requires no network or separate language runtime.

```text
riffskate
riffskate song.feedpak
riffskate --rhythm song.sloppak
riffskate --fullscreen --bass song.feedpak
riffskate --offset-ms -35 path/to/unpacked-song/
riffskate --stem drums --stem guitar song.feedpak
riffskate --list-outputs
```

## Staying awake during practice

While a song plays in either view, Riffskate asks the desktop to keep the
display and system awake. Pausing, reaching the end or leaving practice
releases the request. Library previews leave idle timers alone.

On Linux, Riffskate asks the desktop screensaver service over D-Bus and
requests an idle inhibitor from logind. On Omarchy, Hypridle must honor D-Bus
inhibitors for the screensaver to stay off. Check that `ignore_dbus_inhibit`
is disabled if the screensaver still starts. On macOS and Windows, Riffskate
uses native display and idle sleep requests. A separate Windows screensaver
can still run. Playback continues if a request fails.

## Song library

Launch without a path to browse your library. Riffskate creates **Riffskate Songs**
in your system Documents folder (or home folder if Documents is unavailable).
Use **Settings → Choose folder** to point it at an existing collection. The
background scan includes subfolders, Feedpak and Sloppak archives, and unpacked
song folders. Use **Refresh** after adding songs. Expand **Scan issues** to see
which packages could not be read.

Press **/** to search by title, artist, album or tuning. Use **Down** or **Up**
to select the first or last result, then move through the list with the arrow
keys. **Enter** opens the selected song’s arrangement screen. Press **Enter**
again to start practice.

Sort by artist, title or tuning, click
a star to favourite a song, and use **Favourites** to show just those songs.
The library shows a thumbnail from each package’s JPEG or PNG cover when
available. Click the play button on a row to hear its preview clip. For songs
without a clip, Riffskate plays up to 30 seconds from the middle of the default
mix. Click again to stop. Selecting another preview or opening a song stops the
current one.

In **Settings → Preferred arrangement**, choose Lead, Rhythm, Bass or First
available. A saved choice for a specific song takes priority. If neither choice
is available, Riffskate uses the first playable part. Guitar-pick icons show
lead (L), alternate lead (L+), rhythm (R), bass (B) and other guitar parts (G).
The filled pick marks the selected part. Hover over a pick for its name and tuning.

Select a song to see its cover, artist, album, year and duration. A record
appears when cover art is unavailable. Each arrangement shows its instrument
and tuning. Hover over a row for its full name and ID. Use **Up** and **Down** to
select an arrangement, then press **Enter** or click **Start practice**.
While “Preparing audio…” is visible, Riffskate decodes the full selected tracks,
converts their sample rates if needed and mixes them in memory. Playback starts
as soon as the song is ready. Press Escape to cancel loading outside fullscreen.

Changing the part during practice saves it for next time. The library
displays and sorts by the selected arrangement’s tuning. Escape returns to the
library after leaving fullscreen.

The folder, stars and arrangement IDs are saved in `riffskate/preferences.json`
under your system configuration directory. Choices are keyed by package path,
so moving or renaming a package gives it a fresh entry. Song files stay untouched.

## Tuner and practice scoring

Open **Tuner** from the library or **Tuner and audio input** in Settings.
The back button and **Esc** return to the page you opened it from.
Choose an input device and the channel your instrument is plugged into
(channel 1 by default). Click **Start listening** and allow microphone access
if prompted. Pluck one string at a time. The tuner shows the closest note,
frequency and signed cents relative to A4 = 440 Hz. The centre band is ±5 cents.
Use headphones or a direct input so the backing track doesn't trigger hits.

**Score during practice** is on by default. You can turn it off in the tuner
or arrangement picker. Riffskate remembers your choice. When scoring is on,
the input opens for the practice session and closes when you
return to the library. You can still play if the device is unavailable.
Riffskate processes audio locally. Only the device, channel, input delay and
scoring preference are saved. Audio and scores are never written to disk.

- Each pitched note or chart chord counts once. Play it within 150 ms of the
  chart time. A miss breaks the streak. Accuracy is hits divided by judgments
  so far, shown to one decimal place. The final score includes remaining misses.
- Pause freezes scoring. Seeking or changing arrangements starts a fresh attempt
  from that point. Press Home to start over for a whole-song score.
- If input consistently arrives late, increase **Input delay** by the extra
  latency in milliseconds. The separate `--offset-ms` option only moves the chart.

Chord detection checks the distinct notes in the chart voicing. Octave
doublings can share harmonics, so they do not require separate evidence.
It does not name arbitrary chords, identify the string used for a pitch, or
grade sustain length and technique. Fast runs, distortion, ringing strings,
unisons and harmonics can make judgments less reliable.

## Opening individual songs

Use **Open song** for an archive, or drop a file or unpacked song folder onto
the window. Direct opens use the saved arrangement when available. Explicit
command-line part flags take precedence.

Inspection prints manifest duration and counts chord members as notes. It opens
neither window nor audio device. Playback uses the default system output and
the decoded duration. Use --inspect to find stem IDs. Pass --stem full by
itself to hear a retained mixdown. Positive --offset-ms moves the chart ahead
of the audio. The offset is session-only.

On macOS, you can switch the default output from speakers to AirPods during
playback. Audio may briefly pause while macOS switches devices. If no output
is available, select one in System Settings → Sound and reopen the song.

| Key | Action |
| --- | --- |
| Space | Play or pause |
| Left / Right | Seek five seconds |
| Shift + Left / Right | Seek thirty seconds |
| Home | Return to zero, retaining play or pause |
| Up / Down | Volume in five percentage point steps |
| + / - | Change scroll speed only |
| V | Switch between 3D Highway and 2D Tab |
| I | Toggle and save Inverse strings |
| F | Toggle fullscreen |
| Escape | Leave fullscreen, then close song |

Click or drag the progress line to seek. Switching views keeps your position,
arrangement and current score.

By default, 3D Highway and 2D Tab show the lowest string (low E in standard
tuning) at the top. Turn off **Settings → Inverse strings** to move it to
the bottom. Riffskate remembers your choice between sessions.

### 3D Highway

![Polar Glass highway with a synthetic guitar passage](docs/polar-glass.png)

Read fret numbers below the neck. Larger blocks also show the starting fret
until a slide begins. Match each block’s colour and height to
the labelled strings. **A bar across the highlighted frets means play the
string open.** Its sustain spans the same frets as the bar. Slides use a
narrow trail to show the fret movement. Open-string ghost notes use a dimmer
bar. An × on a bar or block marks a muted note.

The bright strip shows where to place your fretting hand, usually across four
frets. Follow its edges up the highway to see upcoming shifts. The other
frets stay visible but dimmed. Charts can specify a wider or narrower reach.
Without hand positions, Riffskate estimates a four-fret span from the notes.

Play when the block or bar lights up on its string. The vertical guides touch
the white baseline at that instant. Hold through the coloured trail and follow
slides across the neck. Hover a block or bar for the full technique list.

The highway automatically zooms and pans to the frets you need. It shows at
least eight columns, widens for upcoming position changes and keeps held notes
and slide destinations in view. Fret numbers always refer to the instrument.
A longer lookahead can show more of the neck at once.

A frame groups the notes of a chord. Look to the right rail for chord names
and mint lines marking held shapes. The left rail shows sections and measure
numbers. The default lookahead is four seconds. Press **+** for faster travel
and a shorter preview, or **−** to see farther ahead. Audio speed stays fixed.

### 2D Tab

Play each fret at the stationary white line. The coloured line after a fret
shows its sustain. Close notes on the same string can
stagger vertically, with a line back to the string at the exact onset. At very
low scroll speeds, notes that run out of space appear as small onset dots.
Hover a fret marker or dot to see its fret and all techniques.

Named chords appear above the strings at their onset. A line under the chord
name shows when the chart marks a held shape, including under arpeggiated notes.

Accents have a white outline, ghost frets are in parentheses, and muted notes
use ×. Pitched slides have solid sloping tails and unpitched slides have
dashed ones. The slide label gives the destination fret. Bend tails show the
bend direction, and the label gives the peak in semitones. Other marks include
H and P for hammer-on and pull-off, PM for palm mute, NH and PH for harmonics,
~ for vibrato, tr for tremolo, T for tap, → for link to next, pop for pop and
S for slap. Technique labels appear wherever there is room above the string.
Use + to spread out dense passages.

## Verification

The Native workflow runs workspace tests on Linux, macOS and Windows on every
push and pull request. Tests run before lint checks, and a failure on one
platform leaves the other platforms running. CI uses the latest stable Rust.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release
```

Run `cargo test -p riffskate -- paints_frets` for a headless timeline test.
Run `cargo test -p riffskate -- --ignored` separately to test the default
output with the silent extended package. For physical timing checks, use a
known pulse aligned to a chart event. Watch the playhead at the beginning
and end, pause, seek in both directions and repeat after Home. Check each
device separately, especially wireless outputs.

## Distribution

Build natively on each target with the locked dependencies. Copy
`target/release/riffskate` (Windows adds .exe). Embedded fonts and application
code travel in the executable. It uses platform graphics and audio drivers.
Linux needs ALSA, an X11 or Wayland session and a compatible GPU backend.
Build on the oldest supported Linux distribution to control the glibc baseline.
macOS and Windows signing and installer packaging are outside this build.

Riffskate is MIT licensed. For public binaries include applicable dependency
notices and make the corresponding MPL-2.0 Symphonia sources available.
Use `cargo vendor --locked` in a separate release staging area to gather the
locked sources and their licenses. The reference material has separate
[attribution](docs/reference/README.md).

See [architecture and clock](docs/architecture.md), [format and limits](docs/file-format.md),
[dependency decisions](docs/decisions/001-dependencies.md) and [roadmap](docs/roadmap.md).
