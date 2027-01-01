"""Reads KRM Pastrimi's published operational plan (July 2021, PDF) into data/plan-2021.json.
python -I tools/plan.py <plani_operativ.pdf>      Source: prishtinaonline.com/uploads/plani_operativ.pdf"""
import json, re, sys, warnings
warnings.filterwarnings('ignore')
import pymupdf
DAYS = {'HËNË': 0, 'MARTË': 1, 'MËRKURË': 2, 'ENJTE': 3, 'PREMTE': 4, 'SHTUNË': 5, 'DIELË': 6}
runs, cur, odd = [], None, []
for page in pymupdf.open(sys.argv[1]):
    for t in page.find_tables().tables:
        for row in t.extract():
            c = [re.sub(r'\s+', ' ', x or '').strip() for x in row]
            line = ' '.join(c)
            m = re.search(r'E (HËNË|MARTË|MËRKURË|ENJTE|PREMTE|SHTUNË|DIELË)', line)
            if m:
                h = re.search(r'ora (\d\d):', line); k = re.search(r'K- ?(\d*)', line); v = re.search(r'\(01-(\d+)-', line)
                cur = {'day': DAYS[m[1]], 'hour': int(h[1]) if h else 7, 'round': k[1] if k else '', 'truck': v[1] if v else '', 'stops': []}
                runs.append(cur); continue
            if 'Rruga' in c and 'Nr.' in line or cur is None or len(c) < 4: continue
            if not re.match(r'\d+\.?$', c[0]) or not c[1]:
                if line.strip(): odd.append(line)
                continue
            s = c[2].replace(' ', ''); big, small = [], 0
            m = re.search(r'(\d+)x(?:120|240)', s)
            if m: small = int(m[1])
            s = s.replace('X', 'x')
            m = re.match(r'([\d+]*?)=?(\d+)x1[.,]1', s); p = re.match(r'\(?(\d+(?:\+\d+)+)\)?', s)
            if not m and p: big = [int(x) for x in p[1].split('+')]
            elif not m and s.startswith('1.1'): big = [1]
            elif m:
                parts = [int(x) for x in m[1].split('+') if x]; total = int(m[2])
                big = parts if sum(parts) == total or len(parts) > 1 else [total]
            elif s and not small: odd.append(line)
            cur['stops'].append({'street': c[1], 'big': big, 'small': small, 'door': 'X' in c[3].upper()})
runs = [r for r in runs if r['stops']]
json.dump({'source': 'https://www.prishtinaonline.com/uploads/plani_operativ.pdf', 'title': 'KRM Pastrimi, Plani operativ, Korrik 2021', 'runs': runs}, open('data/plan-2021.json', 'w', encoding='utf8'), ensure_ascii=False, indent=0)
print(len(runs), 'runs', sum(len(r['stops']) for r in runs), 'stops', sum(sum(s['big']) for r in runs for s in r['stops']), 'container lifts a week', len({s['street'] for r in runs for s in r['stops']}), 'names; not understood:', len(odd)); print(odd[:25])
