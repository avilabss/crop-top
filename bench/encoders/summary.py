"""Averages of what run.sh writes: python summary.py out/encoders.tsv. Each encoder counts with its better colour setting."""
import csv
import statistics as st
import sys
from collections import defaultdict

best = defaultdict(dict)
for r in csv.DictReader(open(sys.argv[1]), delimiter="\t"):
    kind = ("photo " if r["picture"][0] == "p" else "signature ") + "_".join(r["picture"].split("_")[1:2]) + f" {int(r['limit']) // 1000} KB"
    if r["score"]:
        have = best[kind, r["encoder"]].get(r["picture"])
        if not have or float(r["score"]) > float(have["score"]):
            best[kind, r["encoder"]][r["picture"]] = r
encoders = list(dict.fromkeys(e for _, e in best))
for kind in dict.fromkeys(k for k, _ in best):
    print(kind)
    # Only pictures that every encoder could fit, or the averages compare different ones.
    common = set.intersection(*(set(best[kind, e]) for e in encoders))
    for e in encoders:
        rows = [best[kind, e][p] for p in sorted(common)]
        scores = [float(r["score"]) for r in rows]
        full = sum(r["colour"] == "4:4:4" for r in rows)
        print(f"  {e:26}{st.mean(scores):7.2f}  worst {min(scores):6.2f}  q {st.mean(int(r['quality']) for r in rows):5.1f}"
              f"  {st.mean(int(r['bytes']) for r in rows) / 1000:6.1f} KB  4:4:4 {full}/{len(rows)}  {st.median(float(r['ms']) for r in rows):6.1f} ms")
