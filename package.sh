#!/bin/sh
set -eu
cd "$(dirname "$0")"
test "$(uname -sm)" = 'Linux x86_64' || { echo 'Linux x86_64 required' >&2; exit 1; }
# GPUI embeds Direct3D shaders at build time. Reuse Windows build output
# or compile the exact locked shader source with the Windows SDK under Wine.
if [ -z "${GPUI_SHADERS_DIR:-}" ]; then
    : "${GPUI_FXC_PATH:?Set GPUI_SHADERS_DIR or point GPUI_FXC_PATH at the Windows SDK fxc.exe}"
    fxc=$(realpath "$GPUI_FXC_PATH")
    renderer=$(cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-gnu |
        python3 -c 'import json, sys; print(next(p["manifest_path"] for p in json.load(sys.stdin)["packages"] if p["name"] == "gpui_renderer_d3d11"))')
    export GPUI_SHADERS_DIR="$PWD/target/gpui-shaders"
    mkdir -p "$GPUI_SHADERS_DIR"
    cp "$(dirname "$renderer")/src/shaders.hlsl" "$GPUI_SHADERS_DIR/"
    (
        cd "$GPUI_SHADERS_DIR"
        for module in quad opaque_quad shadow path_tile underline monochrome_sprite subpixel_sprite polychrome_sprite; do
            "${WINE:-wine}" "$fxc" /nologo /T vs_4_1 /E "${module}_vertex" /Fo "${module}_vs.cso" /O3 shaders.hlsl
            "${WINE:-wine}" "$fxc" /nologo /T ps_4_1 /E "${module}_fragment" /Fo "${module}_ps.cso" /O3 shaders.hlsl
        done
    )
fi
cargo build --locked --release --target x86_64-pc-windows-gnu
version=$(cargo metadata --locked --no-deps --format-version 1 |
    python3 -c 'import json, sys; print(json.load(sys.stdin)["packages"][0]["version"])')
out="dist/paste2term-$version-windows-x86_64.zip"
mkdir -p dist
python3 - "$out" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1], "w", compression=zipfile.ZIP_DEFLATED) as z:
    z.write("target/x86_64-pc-windows-gnu/release/paste2term.exe", "paste2term.exe")
    z.write("paste2term.example.toml")
    z.write("README.md")
    z.write("LICENSE")
    z.write("assets/LICENSE-LUCIDE")
PY
sha256sum "$out" > "$out.sha256"
echo "$out"
