# Working on Riffskate

Use stable Rust 2024. Keep song independent of serialization, devices and UI.
Prefer safe code, typed units and small functions. Return contextual errors at I/O boundaries.
Never perform allocation, logging, I/O or locking in the output callback.
Render only from an absolute audio position. Add hardware-free regression tests.
Keep personal packages under ignored testdata/. Use synthetic or openly licensed fixtures.
Update docs and commit each finished milestone locally. Never push without permission.
Run cargo fmt --all -- --check, cargo clippy --workspace --all-targets -- -D warnings,
cargo test --workspace and cargo build --release before delivery.
