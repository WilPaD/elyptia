#!/usr/bin/env bash
# Servidor de prueba aislado en el puerto 3941, con datos de ejemplo y un token para agentes
# (<dir>/token.txt). Todo vive en <dir>: nunca toca tu base. Uso: seed.sh <dir> <repo>
set -e
D=$1; R=$2
export XDG_DATA_HOME=$D/data XDG_CONFIG_HOME=$D/config
mkdir -p $XDG_DATA_HOME $XDG_CONFIG_HOME
fuser -k 3941/tcp >/dev/null 2>&1 || true; sleep 0.3; rm -f $D/srv.db*
export ELYPTIA_DB=$D/srv.db
printf 'contraseña-segura\n' | $R/target/release/elyptia-server user add wilbert --name "Wilbert" >/dev/null 2>&1
$R/target/release/elyptia-server token add wilbert "Claude Code" 2>/dev/null > $D/token.txt
(ELYPTIA_DB=$D/srv.db $R/target/release/elyptia-server --port 3941 > $D/srv.log 2>&1 &); sleep 1
B=http://127.0.0.1:3941/api/v1; H=(-H "Authorization: Bearer $(cat $D/token.txt)" -H 'content-type: application/json')
post(){ curl -s -XPOST "${H[@]}" $B$1 -d "$2"; }
d(){ date -d "$1" +%F; }
post /spaces/1/sprints "{\"name\":\"Sprint 1\",\"start_date\":\"$(d '-3 days')\",\"end_date\":\"$(d '+10 days')\"}" >/dev/null
post /tasks "{\"list_id\":1,\"title\":\"Preparar propuesta\",\"priority\":1,\"due_date\":\"$(d '+2 days')\",\"assignees\":[1]}" >/dev/null
post /tasks "{\"list_id\":1,\"title\":\"Revisar contrato\",\"priority\":2,\"due_date\":\"$(d '-1 days')\"}" >/dev/null
post /tasks/2/dependencies '{"depends_on":1}' >/dev/null
post /spaces '{"name":"Personal"}' >/dev/null
post /lists '{"space_id":2,"name":"Casa"}' >/dev/null
post /tasks '{"list_id":2,"title":"Pagar la luz"}' >/dev/null
post /docs '{"space_id":1,"title":"Plan","markdown":"# Plan\n\nEmpezar por [@Preparar propuesta](elyptia://task/1)."}' >/dev/null
echo listo
