#!/usr/bin/env bash
# Liga o motor de voz e o site. Ctrl+C desliga os dois.
# ./iniciar.sh dev   recarrega o site sozinho enquanto você mexe no código
set -euo pipefail
cd "$(dirname "$0")"
export NEXT_TELEMETRY_DISABLED=1
porta="${PORT:-3000}"
motor="${SUPER_VOZ_PORTA:-8880}"

for p in "$porta" "$motor"; do
    if (exec 3<>"/dev/tcp/127.0.0.1/$p") 2>/dev/null; then
        echo "A porta $p já está em uso. A Super Voz já está aberta? Se não, use PORT=3001 ou SUPER_VOZ_PORTA=8881."
        exit 1
    fi
done

./baixar_modelos.sh
(cd motor && uv sync --quiet)
[ -d node_modules ] || pnpm install

desligar() {
    local filhos
    filhos=$(jobs -p)
    [ -n "$filhos" ] || return 0
    kill $filhos 2>/dev/null || true
    # Um navegador ouvindo uma fala longa prende os dois: depois de 3 s, saem de qualquer jeito.
    for _ in {1..30}; do
        kill -0 $filhos 2>/dev/null || return 0
        sleep 0.1
    done
    kill -9 $filhos 2>/dev/null || true
}
trap 'exit 0' INT TERM
trap desligar EXIT
motor/.venv/bin/super-voz-motor &

if [ "${1:-}" = dev ]; then
    node_modules/.bin/next dev -H 127.0.0.1 -p "$porta" &
else
    # Só monta o site de novo se algum arquivo mudou.
    if [ ! -f .next/PRONTO ] || [ -n "$(find app components lib public next.config.ts package.json -newer .next/PRONTO -print -quit)" ]; then
        echo "Montando o site"
        rm -f .next/PRONTO
        node_modules/.bin/next build >/dev/null
        touch .next/PRONTO # só no fim: uma montagem interrompida não conta
    fi
    node_modules/.bin/next start -H 127.0.0.1 -p "$porta" &
fi
echo "Super Voz: http://localhost:$porta"
wait -n
