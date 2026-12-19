# Native stack, December 2026

Accepted for the first player. Checked the Cargo sparse index publication
dates and rust-version fields, downloaded crate manifests and built on stable
1.100.1. All proposed direct libraries had 2026 releases. Release activity is
a maintenance signal, not a guarantee of future support. Cargo.lock pins the
tested resolution.

| Library | Reviewed version | License and choice |
| --- | --- | --- |
| eframe and egui | 0.38.1 | MIT or Apache-2.0, embedded fonts, native input and painting |
| wgpu | 31.0.1 | MIT or Apache-2.0, use eframe's compatible 30.x to avoid two GPU stacks |
| CPAL | 0.18.2 | Apache-2.0, default device and playback timestamps |
| Symphonia | 0.6.1 | MPL-2.0, pure Rust Vorbis and PCM with no system decoder |
| Rubato | 5.1.1 | MIT or Apache-2.0, offline sinc resampling with audioadapter-buffers 5.2 (same license options) |
| Serde | 1.0.230 | MIT or Apache-2.0, derive local wire types |
| yaml_serde | 0.10.7 | MIT or Apache-2.0, active YAML implementation with Serde integration |
| zip | 9.10.0 | MIT, enable deflate only |
| clap | 4.6.10 | MIT or Apache-2.0, typed options and generated help |
| anyhow | 1.0.105 | MIT or Apache-2.0, contextual errors in the whole workspace |
| thiserror | 2.0.21 | MIT or Apache-2.0, deferred until clients need to match distinct errors |
| tracing | 0.1.45 | MIT, transitive only. CLI and window report failures directly |

Symphonia is the deliberate file-level copyleft exception. Keep its files
unmodified and retain license and corresponding source availability with
binary releases. Our independent implementation is MIT. Keep the separately
licensed Feedpak documents and fixtures outside the runtime.
