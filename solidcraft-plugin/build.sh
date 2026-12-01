#!/bin/sh
# Build the plugin component into wave-lattice-perforated-tube/wave-lattice-perforated-tube.wasm, then check and test it.
# Needs: rustup with the wasm32-unknown-unknown target, wasm-tools, solidcraft-cli.
set -e
cd "$(dirname "$0")"
CARGO="${CARGO:-$(command -v rustup >/dev/null && echo cargo || echo /opt/homebrew/opt/rustup/bin/cargo)}"
(cd wave-lattice-perforated-tube-src && "$CARGO" build --release --target wasm32-unknown-unknown)
wasm-tools component new wave-lattice-perforated-tube-src/target/wasm32-unknown-unknown/release/wave_lattice_perforated_tube_src.wasm -o wave-lattice-perforated-tube/wave-lattice-perforated-tube.wasm
solidcraft-cli plugin check wave-lattice-perforated-tube
if [ "$1" = "--test" ]; then solidcraft-cli plugin test wave-lattice-perforated-tube; fi
# Installable package: the plugin folder without its tests.
rm -f wave-lattice-perforated-tube.zip && zip -qr wave-lattice-perforated-tube.zip wave-lattice-perforated-tube -x 'wave-lattice-perforated-tube/tests/*' && echo "wrote wave-lattice-perforated-tube.zip"
