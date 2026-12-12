#!/bin/bash
# Échoue si le nom de l'ancien service revient dans le code ou les ressources du client mobile.
# Recherche insensible à la casse dans mobile/crates et mobile/assets.
#
# Exceptions justifiées : un motif `grep -E` par ligne, comparé à la ligne trouvée
# (« chemin:numéro:texte »). Garder cette liste vide autant que possible.
EXCEPTIONS=(
)
set -uo pipefail
cd "$(dirname "$0")/.."
mot="disc""ord"  # coupé pour que ce script ne se signale pas lui-même s'il est un jour inclus
trouves=$(grep -rniI --exclude-dir=target -- "$mot" crates assets || true)
for e in "${EXCEPTIONS[@]}"; do
    trouves=$(printf '%s\n' "$trouves" | grep -Ev -- "$e" || true)
done
trouves=$(printf '%s\n' "$trouves" | sed '/^$/d')
if [[ -n $trouves ]]; then
    printf '%s\n' "$trouves"
    echo "check-no-discord : $(printf '%s\n' "$trouves" | wc -l) occurrence(s) interdite(s) dans crates/ ou assets/" >&2
    exit 1
fi
echo "check-no-discord : OK"
