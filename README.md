# Aurora - GPU-accelerated music player (Rust)

## Build from scratch on Windows 11
1. Install Rust: https://rustup.rs (accept defaults). When asked, install the
   "Visual Studio Build Tools" with the "Desktop development with C++" workload.
2. Unzip this folder, open PowerShell inside it, and run:

       cargo clean
       cargo build --release

3. Your app: target\release\aurora.exe (the icon is embedded in the exe).

Shortcuts: Space play/pause, Left/Right seek 5s, Ctrl+Left/Right prev/next, Up/Down volume, M mute.
