#!/usr/bin/env python3
"""Génère assets/icons/icons.json : icônes Material Design Icons (Apache 2.0, viewBox 24x24, chemins
pleins) sous les noms utilisés par l'interface, d'après assets/icons/mapping.json.

usage : gen_icons.py <mdi-paths.json>
mdi-paths.json : {"nom-mdi": "chemin SVG"}, tiré du paquet npm @mdi/js (voir tools/README).
"""
import json, pathlib, sys

root = pathlib.Path(__file__).resolve().parent.parent
paths = json.load(open(sys.argv[1]))
mapping = json.load(open(root / "assets/icons/mapping.json"))
out = {}
for name, mdi in sorted(mapping.items()):
    out[name] = [{"k": "path", "d": paths[mdi]}]
(root / "assets/icons/icons.json").write_text(json.dumps(out, separators=(",", ":")))
print(f"{len(out)} icônes")
