"""Data peta: bangunan, jalan dan tempat usaha dari OpenStreetMap (Overpass),
plus jaringan jalan bernama dari GIS Kemendagri (data HERE)."""
import json
import time

from . import geo, net

MIRRORS = [
    "https://overpass.openstreetmap.fr/api/interpreter",
    "https://overpass-api.de/api/interpreter",
    "https://maps.mail.ru/osm/tools/overpass/api/interpreter",
    "https://overpass.kumi.systems/api/interpreter",
]
JALAN_KEMENDAGRI = "https://gis.dukcapil.kemendagri.go.id/arcgis/rest/services/Jalan_baru/MapServer/2/query"

_SKIP_HW = "motorway|motorway_link|steps|construction|proposed|platform|corridor|elevator|bridleway|cycleway|bus_stop|raceway|abandoned|razed"


def overpass(query, log=print):
    last = None
    for rnd in range(3):
        for url in MIRRORS:
            try:
                txt = net.post_form(url, {"data": query}, timeout=180)
                if txt.lstrip().startswith("{"):
                    return json.loads(txt)
                last = "server sibuk"
            except Exception as e:
                last = e
            log(f"  Server peta {url.split('/')[2]} sibuk, mencoba server lain...")
        time.sleep(5 * (rnd + 1))
    raise ConnectionError(f"Semua server OpenStreetMap sibuk/gagal ({last}). Coba lagi beberapa menit.")


def ambil(lat, lon, radius_m, radius_poi=1000, log=print):
    """Satu permintaan: bangunan (radius), jalan (radius+200 m), POI (radius_poi)."""
    rj = int(radius_m + 200)
    a = f"{lat},{lon}"
    q = f"""[out:json][timeout:170];
(way["building"](around:{int(radius_m)},{a});relation["building"](around:{int(radius_m)},{a}););
out center tags;
way["highway"]["highway"!~"^({_SKIP_HW})$"](around:{rj},{a});
out tags geom;
(nwr["amenity"]["name"](around:{radius_poi},{a});nwr["shop"]["name"](around:{radius_poi},{a});
 nwr["office"]["name"](around:{radius_poi},{a});nwr["craft"]["name"](around:{radius_poi},{a});
 nwr["man_made"="works"](around:{radius_poi},{a});nwr["industrial"](around:{radius_poi},{a});
 nwr["landuse"="industrial"]["name"](around:{radius_poi},{a});nwr["building"~"warehouse|industrial|factory"]["name"](around:{radius_poi},{a}););
out center tags;"""
    data = overpass(q, log)
    bangunan, jalan, poi = {}, [], {}
    for el in data.get("elements", []):
        tags = el.get("tags", {})
        key = (el["type"], el["id"])
        if el["type"] == "way" and "highway" in tags and "geometry" in el:
            pts = [(p["lat"], p["lon"]) for p in el["geometry"]]
            if len(pts) >= 2:
                jalan.append({"id": el["id"], "name": tags.get("name", "").strip(),
                              "highway": tags.get("highway"), "pts": pts})
            continue
        if "center" in el:
            plat, plon = el["center"]["lat"], el["center"]["lon"]
        elif "lat" in el:
            plat, plon = el["lat"], el["lon"]
        else:
            continue
        if "building" in tags and geo.dist_m(lat, lon, plat, plon) <= radius_m:
            bangunan[key] = (plat, plon)
        if tags.get("name") and any(k in tags for k in ("amenity", "shop", "office", "craft", "man_made", "industrial", "landuse", "building")):
            poi[key] = {"name": tags["name"].strip(), "tags": tags, "lat": plat, "lon": plon,
                        "dist": geo.dist_m(lat, lon, plat, plon), "src": "OSM"}
    return list(bangunan.values()), jalan, [p for p in poi.values() if p["dist"] <= radius_poi]


def jalan_kemendagri(lat, lon, radius_m):
    """Ruas jalan bernama (data HERE) dari server Kemendagri. Gagal = daftar kosong."""
    x1, y1, x2, y2 = geo.bbox(lat, lon, radius_m + 300)
    feats, offset = [], 0
    while offset < 20000:   # server membatasi jumlah per permintaan -> ambil per halaman
        try:
            d = net.get_json(JALAN_KEMENDAGRI, {
                "geometry": f"{x1},{y1},{x2},{y2}", "geometryType": "esriGeometryEnvelope",
                "inSR": "4326", "outSR": "4326", "spatialRel": "esriSpatialRelIntersects",
                "where": "st_name <> ' '", "outFields": "st_name", "returnGeometry": "true",
                "orderByFields": "objectid", "resultOffset": offset, "resultRecordCount": 1000,
                "f": "json"}, timeout=60, retries=1)
        except Exception:
            break
        bag = d.get("features", [])
        feats += bag
        if not d.get("exceededTransferLimit") or not bag:
            break
        offset += len(bag)
    out = []
    for f in feats:
        nm = (f["attributes"].get("st_name") or "").strip()
        if not nm:
            continue
        for path in f.get("geometry", {}).get("paths", []):
            pts = [(p[1], p[0]) for p in path]
            if len(pts) >= 2:
                out.append({"name": nm, "pts": pts})
    return out
