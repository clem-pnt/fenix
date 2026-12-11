#!/bin/bash
# versionCode Android d'une version Fenix : 0.3.0 → 30099, 0.4.0-beta.2 → 40002.
# Une version finale passe après toutes ses betas (99), et le code ne dépend que de la version.
set -euo pipefail
v=${1:?usage : $0 X.Y.Z[-beta.N]}
re='^([0-9]+)\.([0-9]+)\.([0-9]+)(-beta\.([0-9]+))?$'
[[ $v =~ $re ]] || { echo "version non gérée : $v (X.Y.Z ou X.Y.Z-beta.N)" >&2; exit 1; }
M=${BASH_REMATCH[1]} m=${BASH_REMATCH[2]} p=${BASH_REMATCH[3]} n=${BASH_REMATCH[5]:-99}
(( m < 100 && p < 100 )) || { echo "hors limites : $v" >&2; exit 1; }
[[ -z ${BASH_REMATCH[4]} ]] || (( n >= 1 && n < 99 )) || { echo "beta hors limites : $v" >&2; exit 1; }
echo $(( M * 1000000 + m * 10000 + p * 100 + n ))
