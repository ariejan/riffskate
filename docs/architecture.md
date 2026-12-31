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

## Practice projection

Both views use the same offset-adjusted position. The 3D highway projects
world coordinates into egui shapes, drawing visible notes from far to near.
Depth is the difference between event time and the current position divided
by the lookahead. At depth zero the projection matches the near neck.

The camera samples fret ranges every 600 ms of chart time and blends four
adjacent ranges with a cubic B-spline. Each sample covers the full lookahead
plus two sample intervals on either side and 350 ms of extra history. This
keeps all visible notes, chord members and slide targets inside the blended
range. Open strings do not pull the camera toward the nut. Slides from open
still include the nut in their range. Each range includes at least eight columns.
During longer rests the nearest event supplies the framing. All camera
movement follows absolute song time, including after a seek or a switch
from tablature.

The camera includes authored hand positions. Inside its wider window, the
highway highlights the anchor in effect at each chart time. Open bars span
that position and chord frames also include any fretted notes outside it.
Without anchors, fretted attacks define a four-fret span that shifts when
a note falls outside it. The first position also covers the lead-in.

Sustains are clipped to the visible time window. Slides interpolate fret
position at each clipped endpoint, so a seek into a slide shows the remaining
path. Short attacks stay lit for 90 ms of chart time. No animation state needs
to be reset on a seek, view change or arrangement change.

## Device clock

A worker decodes enabled mono/stereo stems sequentially with Symphonia and
uses Rubato’s delay-compensated FFT resampler only when the source and device
rates differ. Development builds optimize the decoder and resampler so that
`cargo run` can prepare full songs quickly. Stems
start together, sum at unity and end at the longest decoded length. Output gain
precedes hard clipping. Each input and the resulting mix are capped at 32 million
frames (about 11 minutes at 48 kHz). Memory may reach several hundred MiB during
conversion. The trade buys constant-time random access.

The CPAL output callback latches a packed atomic generation, requested frame
and play bit once per buffer. It writes converted samples or silence. An odd/even
sequence guards the callback's published start frame, exclusive end and predicted
DAC time on a monotonic epoch. Only the UI retries a concurrent read. The estimate
is start plus elapsed device-rate frames since that prediction, bounded by the
request, submitted end and audio length. The prediction uses playback minus
callback timestamps from CPAL. Position advances into the last buffer even as
silence follows. A new generation immediately invalidates previous snapshots.
Pause freezes at the audible estimate, and resume queues from that frame.
Queued sound can persist briefly on pause or seek. Backend timestamp error,
wireless latency and display scanout remain unmeasured. Positive visual offset
advances notation only. No UI frame duration enters transport math.

## Live instrument input

The library allocates the tuner on the heap when opened and drops it on
leaving the page. This keeps the page enum small across audio backends,
including Windows where the tuner holds a larger stream handle.

The CPAL capture callback publishes one channel into a preallocated atomic ring.
The UI copies the newest 100 ms of samples and rejects stale or overwritten
windows. Detection runs outside the audio callbacks. The tuner estimates a
single fundamental with a downsampled YIN difference function. Chord checks
fit the chart pitches and their harmonics to the input. Frequencies come from
the arrangement’s string pitches, fret, capo, tuning offsets and cent shift.

Scoring uses absolute audible position minus half the analysis window and the
configured input delay. A chronological cursor tracks hits and misses separately
from rendering. A repeated pitch needs evidence of release or a new attack.
Input is sampled on UI updates, so skipped frames can lose short attacks.

The design was informed by the fee[dB]ack fork’s
[YIN tuner](https://github.com/kipcd/feedBack/blob/main/plugins/tuner/workers/yin.js)
and [note detection plugin](https://github.com/kipcd/feedBack-plugin-notedetect/blob/main/screen.js).
The Rust implementation uses synthetic signals in hardware-free tests.
