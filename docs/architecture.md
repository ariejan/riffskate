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

## Device clock

A worker decodes enabled mono/stereo stems sequentially with Symphonia and
resamples with Rubato's delay-compensated whole-input sinc processing. Stems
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
