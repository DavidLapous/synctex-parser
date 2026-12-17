#!/usr/bin/env python3
"""Run Verus on the executable Rust of the production direct-marker query."""
import argparse
from pathlib import Path
import re
import runpy
import subprocess
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verus", default="verus")
    parser.add_argument("--negative-controls", action="store_true")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    source = (root / "src/direct_sheet.rs").read_text(encoding="utf-8").replace("#[cfg(test)]\n", "")
    source = re.sub(r"->\s*([^{}\n]+?)\s*/\*verus-result (\w+)\*/", r"-> (\2: \1)", source)
    source = re.sub(r"/\*verus\b(.*?)\*/", r"\1", source, flags=re.S)
    adapter = runpy.run_path(str(root / "proofs/verify-direct-boundaries.py"))
    between, replace, insert = (adapter[k] for k in ("between", "replace_one", "insert"))
    parser = (root / "src/parser.rs").read_text()
    streamed = (root / "proofs/stream_direct.rs").read_text()
    last = between(parser, "for (input, (tag, _)) in parsed.inputs.iter().enumerate() {", "\n    }")
    streamed = insert(streamed, "LAST", last, "        ")
    lookup = between(parser, "            let input = *latest.get(&marker.tag)?;", "            let line = u32::try_from(marker.line)")
    lookup = "let input = *latest.get(&tag)?;\n" + replace(lookup, "parsed.inputs[input].1.trim().is_empty()", "blank[input]").strip()
    streamed = insert(streamed, "LOOKUP", lookup, "    ")
    keep = between(parser, "        .filter(|record| ", ")\n        .map(|record| {")
    value = between(parser, ".map(|record| {\n            let evidence = ", ";\n            let (input_tag, spelling)")
    streamed = insert(streamed, "KEEP", f"if {keep} {{ anchors.push({value}); }}", "        ")
    source = ("use vstd::prelude::*;\nuse vstd::std_specs::hash::hash_map_wf;\n"
              "use std::collections::HashMap;\nverus! {\nbroadcast use vstd::std_specs::hash::group_hash_axioms;\n"
              + source + "\n" + streamed + "\n}\n")
    controls = (
        ("horizontal marker equality", "record.marker.h == point.h\n        && record", "true\n        && record"),
        ("vertical marker equality", "record.marker.v == point.v\n        && left", "true\n        && left"),
        ("inclusive right edge", "point.h <= right", "point.h < right"),
        ("owner top edge", "top <= point.v", "true"),
        ("original occurrence index", "hits.push(index);", "hits.push(0);"),
        ("projected occurrence evidence", "anchors.push(records[hits[at]].anchor);",
         "anchors.push(records[hits[0]].anchor);"),
        ("projected occurrence order", "anchors.push(records[hits[at]].anchor);",
         "anchors.insert(0, records[hits[at]].anchor);"),
        ("latest declaration", "latest.insert(*tag, input);", "latest.insert(*tag, 0);"),
        ("blank shadow", "if blank[input]", "if !blank[input]"),
        ("streaming multiplicity", "anchors.push(record.anchor);", "anchors.insert(0, record.anchor);"),
    ) if args.negative_controls else ()
    with tempfile.TemporaryDirectory(prefix="synctex-direct-sheet-") as tmp:
        path = Path(tmp) / "direct_sheet.rs"
        command = [args.verus, "--edition=2024", "--crate-type=lib", "--no-cheating", "--triggers-mode=silent", str(path)]
        path.write_text(source, encoding="utf-8")
        subprocess.run(command, check=True)
        for label, old, new in controls:
            if source.count(old) != 1:
                raise SystemExit(f"Cannot uniquely locate {label} mutation")
            path.write_text(source.replace(old, new, 1), encoding="utf-8")
            attempt = subprocess.run(command, capture_output=True, text=True)
            if attempt.returncode != 1 or not any(message in attempt.stderr for message in (
                "assertion failed", "postcondition not satisfied", "invariant not satisfied",
            )):
                raise SystemExit(f"No proof failure for {label}:\n{attempt.stderr}")
            print(f"Rejected mutation for {label}.")


if __name__ == "__main__":
    main()
