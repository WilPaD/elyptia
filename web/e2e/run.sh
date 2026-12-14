#!/usr/bin/env bash
# Pruebas de extremo a extremo en Chrome (sin cabeza) contra un servidor de prueba aislado.
#
#   web/e2e/run.sh                 todas (menos «push», que necesita Internet)
#   web/e2e/run.sh equipo paneles  solo esas
#
# Antes: pnpm -C web build && cargo build --release -p elyptia-server
# Cada prueba arranca un servidor nuevo en el puerto 3941 con datos en una carpeta temporal
# (nunca toca tu base) y la API de ClickUp falsa en el 3952. Sale con error si algo falla.
set -u
E2E=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$E2E/../.." && pwd)
SERVER=$REPO/target/release/elyptia-server

if [ ! -x "$SERVER" ]; then
  echo "Falta el servidor: pnpm -C web build && cargo build --release -p elyptia-server" >&2
  exit 2
fi
for cmd in node google-chrome python3 fuser; do
  command -v "$cmd" >/dev/null || { echo "Falta «$cmd»" >&2; exit 2; }
done

if [ $# -gt 0 ]; then
  TESTS=("$@")
else
  TESTS=()
  for f in "$E2E"/*.mjs; do
    n=$(basename "$f" .mjs)
    [ "$n" = push ] || TESTS+=("$n")
  done
fi

OUT=$(mktemp -d -t elyptia-e2e-XXXXXX)
fuser -k 3952/tcp >/dev/null 2>&1
python3 -I "$E2E/fake_clickup.py" 3952 >/dev/null 2>&1 &
FAKE=$!
export ELYPTIA_CLICKUP_API=http://127.0.0.1:3952
trap 'kill $FAKE 2>/dev/null; fuser -k 3941/tcp >/dev/null 2>&1' EXIT

failed=()
for t in "${TESTS[@]}"; do
  if [ ! -f "$E2E/$t.mjs" ]; then
    echo "== $t: no existe" >&2
    failed+=("$t")
    continue
  fi
  bash "$E2E/seed.sh" "$OUT/servidor" "$REPO" >/dev/null
  timeout 300 node "$E2E/$t.mjs" http://127.0.0.1:3941 "$OUT" "$(cat "$OUT/servidor/token.txt")" >"$OUT/$t.log" 2>&1
  code=$?
  summary=$(grep -E "correctas" "$OUT/$t.log" | tail -1)
  if [ $code -ne 0 ] || grep -qE "^✗|^FALLO|^CONSOLA" "$OUT/$t.log"; then
    echo "✗ $t ${summary:-(sin resumen)}"
    grep -E "^✗|^FALLO|^CONSOLA" "$OUT/$t.log" | cut -c1-300 | sed 's/^/    /'
    failed+=("$t")
  else
    echo "✓ $t ${summary}"
  fi
done

echo
echo "Registros y capturas: $OUT"
if [ ${#failed[@]} -gt 0 ]; then
  echo "Fallaron: ${failed[*]}"
  exit 1
fi
