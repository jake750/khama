"""How much of the readers' code each set of inputs reaches: the hand-written seeds, 10,000 random
inputs per reader (src/fuzz.rs), and what coverage-guided fuzzing kept.

The readers' code = every function of Khama that at least one of the three sets entered. Regions are
LLVM's: one per straight piece of code between two branches."""

import glob
import json
import os
import re
import subprocess
import tempfile

READERS = os.environ["READERS"].split()
SETS = {"seeds": ["seeds"], "random": ["random"], "guided": ["corpus", "seeds"]}

host = subprocess.run(["rustc", "+nightly", "--print", "sysroot"], capture_output=True, text=True, check=True).stdout.strip()
tools = os.path.dirname(glob.glob(f"{host}/lib/rustlib/*/bin/llvm-cov")[0])
binary = next(p for p in glob.glob("target/**/coverage/**/release/readers", recursive=True) if os.path.isfile(p))


def regions(kind):
    """{(function, file): {region: hit}} after running every input of this set."""
    raw = tempfile.mkdtemp()
    for r in READERS:
        dirs = [f"{d}/{r}" for d in SETS[kind] if os.path.isdir(f"{d}/{r}")]
        if dirs:
            env = os.environ | {"KHAMA_FUZZ": r, "LLVM_PROFILE_FILE": f"{raw}/{r}.profraw"}
            subprocess.run([binary, "-runs=0", *dirs], env=env, stderr=subprocess.DEVNULL, check=False)
    data = f"{raw}/all.profdata"
    subprocess.run([f"{tools}/llvm-profdata", "merge", "-sparse", *glob.glob(f"{raw}/*.profraw"), "-o", data], check=True)
    out = subprocess.run([f"{tools}/llvm-cov", "export", binary, f"-instr-profile={data}"], capture_output=True, text=True, check=True)
    found = {}
    for f in json.loads(out.stdout)["data"][0]["functions"]:
        file = f["filenames"][0]
        m = re.search(r"src-tauri/src/(.+)$", file)
        if not m or m[1] == "fuzz.rs":
            continue
        at = found.setdefault((m[1], tuple(f["regions"][0][:2])), {})
        for r in f["regions"]:
            if r[7] == 0 and r[5] == 0:
                at[tuple(r[:4])] = at.get(tuple(r[:4]), False) or r[4] > 0
    return found


found = {k: regions(k) for k in SETS}
reached = {f for k in SETS for f, r in found[k].items() if any(r.values())}
files = sorted({f[0] for f in reached})
table = {}
for file in [*files, "all"]:
    row = {}
    for k in SETS:
        hits = [h for f in reached if file in (f[0], "all") for h in found[k].get(f, {}).values()]
        row[k] = (sum(hits), len(hits))
    table[file] = row | {"functions": sum(1 for f in reached if file in (f[0], "all"))}

print("| File | Functions | Regions | Seeds | Random | Guided |\n|---|--:|--:|--:|--:|--:|")
for file, r in table.items():
    cells = " | ".join(f"{100 * r[k][0] / max(r[k][1], 1):.1f}%" for k in SETS)
    print(f"| {file} | {r['functions']} | {r['guided'][1]} | {cells} |")

print("\n| Reader | Inputs run | Kept | Crashes |\n|---|--:|--:|--:|")
runs = {}
for r in READERS:
    log = open(f"{r}.log", encoding="utf-8", errors="replace").read()
    m = re.search(r"number_of_executed_units: (\d+)", log)
    runs[r] = (int(m[1]) if m else 0, len(os.listdir(f"corpus/{r}")), len(os.listdir(f"artifacts/{r}")))
    print(f"| {r} | {runs[r][0]:,} | {runs[r][1]:,} | {runs[r][2]} |")
json.dump({"coverage": table, "runs": runs}, open("coverage.json", "w"), indent=1)
