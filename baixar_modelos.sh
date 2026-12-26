#!/usr/bin/env bash
# Baixa a Kokoro e o criador de clones (cerca de 350 MB) para ~/.cache/super-fone,
# a mesma pasta do Super Fone. O que já estiver lá não é baixado de novo.
set -euo pipefail
destino="${SUPER_VOZ_MODELOS:-$HOME/.cache/super-fone}"
mkdir -p "$destino/inno-kokoro"
baixar() {
    [ -s "$destino/$2" ] && return
    echo "Baixando $2"
    curl -fL --progress-bar "$1" -o "$destino/$2.parcial"
    mv "$destino/$2.parcial" "$destino/$2"
}
kokoro=https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0
for f in kokoro-v1.0.fp16-gpu.onnx voices-v1.0.bin; do baixar "$kokoro/$f" "$f"; done
inno=https://huggingface.co/remsky/kokoro-inno-clone-tuner/resolve/1c8bc7bf43125cfb2dbe61ba70dd105f21f73192
for f in model.onnx model.safetensors; do baixar "$inno/$f" "inno-kokoro/$f"; done
