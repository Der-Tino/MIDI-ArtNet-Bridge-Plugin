#!/usr/bin/env python3
"""Collect the licences of all Rust crates built into the plugin into one text file.

MIT, Apache, BSD and similar licences ask that their copyright and licence text come along
with the binary; this file does that for every crate in the build. Run from the repo root
after the build (cargo has downloaded everything by then):

    python3 tools/third_party_licenses.py target/bundled/THIRD-PARTY-LICENSES.txt [target-triple ...]

It also prints a list of licence expressions and stops with an error for one that does not
go with the GPL (so it can't slip into a release unnoticed).
"""
import json, pathlib, subprocess, sys

# licences (SPDX ids) that may be combined into a GPL-3.0-or-later program
OK = {
    "MIT", "MIT-0", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause",
    "ISC", "Zlib", "0BSD", "Unlicense", "CC0-1.0", "BSL-1.0", "MPL-2.0", "Unicode-DFS-2016",
    "Unicode-3.0", "CDLA-Permissive-2.0", "LGPL-2.1", "LGPL-2.1-or-later", "LGPL-3.0",
    "GPL-3.0", "GPL-3.0-only", "GPL-3.0-or-later", "GPLv3", "GPL-2.0-or-later", "BlueOak-1.0.0",
    # fonts embedded as data (egui's default fonts): free licences, their texts are shipped below
    "OFL-1.1", "Ubuntu-font-1.0",
}
LICENSE_FILES = ("license", "licence", "copying", "notice", "unlicense", "copyright")


def split_top(expr: str, op: str) -> list:
    """Split an SPDX expression at `op` outside of brackets"""
    parts, depth, cur, toks = [], 0, [], expr.replace("(", " ( ").replace(")", " ) ").split()
    for tok in toks:
        if tok == "(":
            depth += 1
        elif tok == ")":
            depth -= 1
        if tok == op and depth == 0:
            parts.append(" ".join(cur))
            cur = []
        else:
            cur.append(tok)
    parts.append(" ".join(cur))
    return [p.strip() for p in parts if p.strip()]


def fits(expr: str) -> bool:
    """True when the expression allows a GPL-compatible choice"""
    expr = expr.strip().replace("/", " OR ")
    while expr.startswith("(") and expr.endswith(")") and len(split_top(expr, "OR")) == 1 and len(split_top(expr, "AND")) == 1:
        expr = expr[1:-1].strip()
    alts = split_top(expr, "OR")
    if len(alts) > 1:
        return any(fits(a) for a in alts)
    ands = split_top(expr, "AND")
    if len(ands) > 1:
        return all(fits(a) for a in ands)
    return expr in OK


def main():
    out = pathlib.Path(sys.argv[1])
    targets = [t.strip() for t in sys.argv[2:] if t.strip()]
    cmd = ["cargo", "metadata", "--format-version", "1"]
    for t in targets:
        cmd += ["--filter-platform", t]
    try:
        meta = json.loads(subprocess.check_output(cmd))
    except subprocess.CalledProcessError:
        # unknown target name: then everything (lists a few crates too many, never too few)
        meta = json.loads(subprocess.check_output(cmd[:4]))
    pkgs = {p["id"]: p for p in meta["packages"]}
    # only what the plugin itself links (not build tools like xtask)
    root = next(n for n in meta["resolve"]["nodes"] if pkgs[n["id"]]["name"] == "dmx_bridge")
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    seen, todo = set(), [root["id"]]
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        for d in nodes[i]["deps"]:
            # skip pure build/dev dependencies
            if any(k.get("kind") in (None, "normal") for k in d["dep_kinds"]):
                todo.append(d["pkg"])
    used = sorted((pkgs[i] for i in seen if pkgs[i]["name"] != "dmx_bridge"), key=lambda p: (p["name"], p["version"]))

    bad, text = [], []
    text.append("Third-party components built into MIDI ArtNet Bridge\n")
    text.append("=" * 60 + "\n\n")
    text.append("MIDI ArtNet Bridge itself is under the GNU GPL 3.0 or later (LICENSE.txt).\n")
    text.append("The fixture library comes from QLC+ (Apache 2.0, QLCPLUS-LICENSE.txt); the fonts are under\n")
    text.append("the SIL Open Font License 1.1 (*-OFL.txt). Below: every Rust crate in the build, its licence\n")
    text.append("and the licence text it ships with.\n\n")
    for p in used:
        lic = p.get("license") or ("see " + p["license_file"] if p.get("license_file") else "?")
        if not fits(lic):
            bad.append(f'{p["name"]} {p["version"]}: {lic}')
        text.append("-" * 60 + "\n")
        text.append(f'{p["name"]} {p["version"]}  –  {lic}\n')
        if p.get("repository"):
            text.append(p["repository"] + "\n")
        d = pathlib.Path(p["manifest_path"]).parent
        # licence files at the top, and in sub-folders (e.g. the texts of embedded fonts)
        files = sorted(
            f
            for f in list(d.glob("*")) + list(d.glob("*/*")) + list(d.glob("*/*/*"))
            if f.is_file()
            and (f.name.lower().startswith(LICENSE_FILES) or f.stem.upper() in ("OFL", "UFL"))
            and "target" not in f.parts
        )
        for f in files:
            try:
                body = f.read_text(encoding="utf-8", errors="replace").strip()
            except OSError:
                continue
            text.append(f"\n[{f.relative_to(d).as_posix()}]\n{body}\n")
        if not files:
            text.append("(no licence file in the crate – licence as stated above)\n")
        text.append("\n")
    out.write_text("".join(text), encoding="utf-8")

    summary = {}
    for p in used:
        summary.setdefault(p.get("license") or "?", []).append(p["name"])
    print(f"{len(used)} crates:")
    for k in sorted(summary):
        print(f"  {k}: {len(summary[k])}")
    if bad:
        print("Not clearly GPL-compatible – check by hand:")
        for b in bad:
            print("  " + b)
        sys.exit(1)


if __name__ == "__main__":
    main()
