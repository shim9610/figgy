"""Converts an OSM extract (.osm.pbf) into three GeoJSON layers for the map
benchmark (see ../BENCHMARKS.md): buildings (polygons), roads (lines) and
named POIs (points). Needs `pip install osmium`.

    python3 osm_to_geojson.py Seoul.osm.pbf OUT_DIR
"""
import json, sys, osmium
src, out = sys.argv[1], sys.argv[2]
fx = osmium.geom.GeoJSONFactory()
files = {k: open(f"{out}/seoul_{k}.geojson", "w") for k in ("buildings", "roads", "pois")}
first = {k: True for k in files}
for f in files.values(): f.write('{"type":"FeatureCollection","features":[\n')
def emit(k, geom, props):
    f = files[k]
    if not first[k]: f.write(",\n")
    first[k] = False
    f.write('{"type":"Feature","properties":%s,"geometry":%s}' % (json.dumps(props), geom))
class H(osmium.SimpleHandler):
    def node(self, n):
        if "name" in n.tags and ("amenity" in n.tags or "shop" in n.tags or "tourism" in n.tags):
            emit("pois", fx.create_point(n), {"name": n.tags.get("name"), "kind": n.tags.get("amenity") or n.tags.get("shop") or n.tags.get("tourism")})
    def way(self, w):
        if "highway" in w.tags:
            try: emit("roads", fx.create_linestring(w), {"highway": w.tags.get("highway")})
            except Exception: pass
    def area(self, a):
        if "building" in a.tags:
            try: emit("buildings", fx.create_multipolygon(a), {"levels": a.tags.get("building:levels")})
            except Exception: pass
H().apply_file(src, locations=True)
for f in files.values(): f.write("\n]}\n"); f.close()
