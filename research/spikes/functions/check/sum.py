import json, sys
r = [json.loads(l) for f in sys.argv[1:] for l in open(f)]
wrong = lambda x: x["missing"] > 0 or x["false"] > 0 or x["broken"] > 0
for h in ("sampled", "adaptive", "proven"):
    q = [x for x in r if x["how"] == h]
    if q: print(f"{h:9} {len(q)} pictures, {sum(map(wrong, q))} wrong, {sum(x['ms'] for x in q):.1f} ms in all, slowest {max(x['ms'] for x in q):.1f} ms ({max(q, key=lambda x: x['ms'])['f']})")
for x in r:
    if x["how"] == "proven" and wrong(x): print("  ", x)
