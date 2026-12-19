# Delivery sequence

1. Establish workspace, domain types, CI and project conventions.
2. Bound package reads, import v1 and legacy charts and expose headless inspection.
3. Decode and mix offline, drive transport from device output frames.
4. Render scrolling tablature and wire keyboard and arrangement controls.
5. Exercise the release executable with known signals and document distribution.

Next, measure latency across actual devices and stress-test large libraries of
user-provided packages before adding A/B practice loops.

## First release verification

All five stages have Linux implementations. The local release was exercised
with software Vulkan under Xvfb, an ALSA null device, the upstream fixtures
and a synthetic 32 kHz mono pulse archive. Null output runs without a reliable
wall-time pace. It exercises callbacks but cannot establish audible alignment.
The timing tests separately isolate presentation delay, skipped visual frames,
impulse position after conversion, seek and restart.

Before wider distribution, run native CI on Apple Silicon and Windows x64,
check real DAC latency and sustained frame times on all three platforms,
and test signing and dependency notices. Measure peak memory at 96 kHz and
with multiple long stems. Consider bounded streaming if the current full-track
limits exclude common recordings.
