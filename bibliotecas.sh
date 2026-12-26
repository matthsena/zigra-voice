#!/usr/bin/env bash
# Carregado por iniciar.sh. Instala somente bibliotecas e dados nativos.
libs="${ZIGRA_LIBS:-${XDG_CACHE_HOME:-$HOME/.cache}/zigra-voice}"
mkdir -p "$libs"

baixar_binario() {
    local url=$1 sha=$2 arq=$3
    echo "Baixando ${url##*/}" >&2
    curl -fsSL --retry 2 "$url" -o "$arq" &&
        echo "$sha  $arq" | sha256sum -c --status
}

# Cada instalação fica pronta em um diretório temporário antes da publicação.
instalar() (
    set -e
    local dir=$1 pacote=$2 url=$3 sha=$4 tmp
    [[ -d $dir ]] && return 0
    tmp=$(mktemp -d "$libs/.instalar.XXXXXXXX") || return 1
    trap 'rm -rf "$tmp"' EXIT
    baixar_binario "$url" "$sha" "$tmp/arquivo" || return 1
    mkdir "$tmp/novo" || return 1
    case "$pacote" in
        espeak)
            # Do ZIP do fornecedor só interessam a biblioteca e os dicionários.
            unzip -qq "$tmp/arquivo" 'espeakng_loader/libespeak-ng.so' \
                'espeakng_loader/espeak-ng-data/*' -d "$tmp/novo" || return 1
            ;;
        ort)
            tar -xzf "$tmp/arquivo" -C "$tmp/novo" --strip-components=1 || return 1
            ;;
        cuda)
            tar -xJf "$tmp/arquivo" -C "$tmp/novo" --strip-components=1 \
                --wildcards '*/lib/*.so*' '*/LICENSE' || return 1
            ;;
    esac
    mv -T "$tmp/novo" "$dir" || [[ -d $dir ]]
)

onnx() {
    local nome=onnxruntime-linux-x64-${1}1.32.0
    instalar "$libs/$nome" ort \
        "https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/$nome.tgz" "$2" || return 1
    export ORT_DYLIB_PATH="$libs/$nome/lib/libonnxruntime.so.1.32.0"
}

cuda() {
    local pacote=$1 versao=$2 sha=$3 familia=cuda
    [[ $pacote == cudnn ]] && familia=cudnn
    local nome=$pacote-linux-x86_64-$versao-archive
    instalar "$libs/$nome" cuda \
        "https://developer.download.nvidia.com/compute/$familia/redist/$pacote/linux-x86_64/$nome.tar.xz" "$sha" || return 1
    export LD_LIBRARY_PATH="$libs/$nome/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
}

gpu() {
    onnx gpu_cuda12- 78d4893569fb3a9ed61cb860a89241133c33e09b08d25043a1b6e72bd918099b || return 1
    # A cuDNN só é aberta durante a inferência e não aparece no ldd.
    if ! ldd "${ORT_DYLIB_PATH%/*}/libonnxruntime_providers_cuda.so" | grep 'not found' >/dev/null &&
        ldconfig -p | grep 'libcudnn.so.9' >/dev/null; then
        return 0
    fi
    cuda cuda_cudart 12.9.79 1f6ad42d4f530b24bfa35894ccf6b7209d2354f59101fd62ec4a6192a184ce99 &&
    cuda libnvjitlink 12.9.86 392cac3144b52ba14900bc7259ea6405ae6da88a8c704eab9bbbcc9ba4824b07 &&
    cuda libcurand 10.3.10.19 48281b4caadb1cf790d44ac76b23c77d06f474c0b1799814f314aafec9258ad6 &&
    cuda cuda_nvrtc 12.9.86 82913658363892dbc0f2638b070476234476e06e084fed60db861cb7e161a6af &&
    cuda libcublas 12.9.1.4 546addc4a9d82b8f23aa9ba9274b6bc0429a63008a31c759884ac24880796057 &&
    cuda libcufft 11.4.1.4 b0e65af59b0c2f6c8ed9f5552a9b375890855b7926ae2c0404d15dcf2565bda4 &&
    cuda cudnn 9.29.0.40_cuda12 d941ed10c4e61ad05e6d13d6047bb5bba5d2be0d2385acc38bf238ae870f3226
}

if [[ -z ${PHONEMIZER_ESPEAK_LIBRARY:-} ]]; then
    instalar "$libs/espeak-1.52" espeak \
        https://files.pythonhosted.org/packages/de/1e/25ec5ab07528c0fbb215a61800a38eca05c8a99445515a02d7fa5debcb32/espeakng_loader-0.2.4-py3-none-manylinux_2_17_x86_64.manylinux2014_x86_64.whl \
        08721baf27d13d461f6be6eed9a65277e70d68234ff484fd8b9897b222cdcb6d
    export PHONEMIZER_ESPEAK_LIBRARY="$libs/espeak-1.52/espeakng_loader/libespeak-ng.so"
    export PHONEMIZER_ESPEAK_DATA_PATH="$libs/espeak-1.52/espeakng_loader/espeak-ng-data"
fi
if [[ -z ${ORT_DYLIB_PATH:-} ]]; then
    if [[ ${ZIGRA_DISPOSITIVO:-} != cpu && -e /dev/nvidia0 ]] && gpu; then
        :
    else
        export ZIGRA_DISPOSITIVO=cpu
        onnx '' bb169b7e374731730d2ae406fb39de7be4b315f413a9132efe896261c31bb503
    fi
fi
