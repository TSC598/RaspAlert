# 地図データ（assets/map.json）を作る
# 引数：陸、湖、国境、プレート境界、都市のGeoJSON（Natural Earthとfraxen/tectonicplates）
import json
import os
import sys

sys.stdout.reconfigure(encoding='utf-8')
here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
land, lakes, borders, plates, places = sys.argv[1:6]


def rnd(ring):
    out = []
    for lo, la, *_ in ring:
        p = (round(lo, 3), round(la, 3))
        if not out or out[-1] != p:
            out.append(p)
    return out


def polys(path):
    res = []
    for f in json.load(open(path, encoding='utf-8'))['features']:
        g = f['geometry']
        if g is None:
            continue
        ps = [g['coordinates']] if g['type'] == 'Polygon' else g['coordinates']
        for p in ps:
            r = rnd(p[0])
            if len(r) >= 4:
                res.append(r)
    return res


def lines(path):
    res = []
    for f in json.load(open(path, encoding='utf-8'))['features']:
        g = f['geometry']
        if g is None:
            continue
        ls = [g['coordinates']] if g['type'] == 'LineString' else g['coordinates']
        for l in ls:
            r = rnd(l)
            if len(r) >= 2:
                res.append(r)
    return res


cities = []
for f in json.load(open(places, encoding='utf-8'))['features']:
    p = f['properties']
    if p['scalerank'] <= 3 or p['worldcity'] or p['adm0cap']:
        cities.append([p['nameascii'] or p['name'], round(p['latitude'], 3), round(p['longitude'], 3), p['scalerank']])

NOTICE = {
    'plates': 'Contains information from World tectonic plates and boundaries (https://github.com/fraxen/tectonicplates) by Hugo Ahlenius, Nordpil, based on Bird, P. (2003) An updated digital model of plate boundaries, G3 4(3) 1027, doi:10.1029/2001GC000252, which is made available under the ODC Attribution License v1.0 (https://opendatacommons.org/licenses/by/1-0/). The plates field of this file is a derivative database (boundary lines only, coordinates rounded to 0.001 degrees), likewise made available under ODC-By v1.0.',
    'land,lakes,borders,cities': 'Made with Natural Earth (https://www.naturalearthdata.com/), public domain.',
}

out = {
    'notice': NOTICE,
    'land': polys(land),
    'lakes': polys(lakes),
    'borders': lines(borders),
    'plates': lines(plates),
    'cities': cities,
}
with open(os.path.join(here, 'assets', 'map.json'), 'w', encoding='utf-8') as f:
    json.dump(out, f, ensure_ascii=False, separators=(',', ':'))
print(f"陸{len(out['land'])}、湖{len(out['lakes'])}、国境{len(out['borders'])}、プレート境界{len(out['plates'])}、都市{len(cities)}")
