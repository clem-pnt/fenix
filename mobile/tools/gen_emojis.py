"""Génère assets/emojis.txt (sélecteur d'emojis) depuis emoji-test.txt d'Unicode 15.0.
Usage : python3 -I tools/gen_emojis.py emoji-test.txt assets/emojis.txt
Catégories du sélecteur mobile de Discord ; variantes de teint exclues."""
import sys
GROUPS = {'Smileys & Emotion': 'Personnes', 'People & Body': 'Personnes', 'Animals & Nature': 'Nature',
          'Food & Drink': 'Nourriture', 'Activities': 'Activités', 'Travel & Places': 'Voyages',
          'Objects': 'Objets', 'Symbols': 'Symboles', 'Flags': 'Drapeaux'}
ORDER = ['Personnes', 'Nature', 'Nourriture', 'Activités', 'Voyages', 'Objets', 'Symboles', 'Drapeaux']
cats, cur = {k: [] for k in ORDER}, None
for line in open(sys.argv[1], encoding='utf-8'):
    if line.startswith('# group:'):
        cur = GROUPS.get(line.split(':', 1)[1].strip())
        continue
    if not cur or line.startswith('#') or '; fully-qualified' not in line: continue
    cps = [int(x, 16) for x in line.split(';')[0].split()]
    if any(0x1F3FB <= c <= 0x1F3FF for c in cps): continue
    em, name = line.split('#', 1)[1].strip().split(' ', 1)
    name = name.split(' ', 1)[1].replace(' ', '_').replace(':', '').replace('’', '').lower()
    cats[cur].append(em + '\t' + name)
out = []
for k in ORDER: out += ['@@' + k] + cats[k]
open(sys.argv[2], 'w', encoding='utf-8').write('\n'.join(out) + '\n')
print(len(out))
