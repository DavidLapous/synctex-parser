#!/usr/bin/env python3
"""Verify the production terminal inverse scan, candidate pairing and PDF point transform."""
import argparse
from pathlib import Path
import re
import subprocess
import tempfile
import textwrap


def replace_one(source, old, new):
    if source.count(old) != 1:
        raise SystemExit(f"Expected exactly one source fragment: {old!r}")
    return source.replace(old, new, 1)


def between(source, start, end):
    if source.count(start) != 1:
        raise SystemExit(f"Could not uniquely find source fragment: {start!r}")
    _, _, after = source.partition(start)
    result, boundary, _ = after.partition(end)
    if not boundary:
        raise SystemExit(f"Could not find closing fragment: {end!r}")
    return result


def insert(template, marker, fragment, indentation):
    block = textwrap.indent(textwrap.dedent(fragment).strip(), indentation)
    return replace_one(template, f"{indentation}/* {marker} */", block)


def inverse_source(template, parser):
    pair = between(parser, "let mut selected_nodes: Vec<usize> = ", ";\n\n    let graphics_boxes")
    # The proof provides exactly the effective link triple read by these closures.
    pair = re.sub(r"\b(data_tag|data_line|data_col)\(", r"\1(keys, ", pair)
    pair = replace_one(pair, "container.into_iter().collect()", "singleton_vec(container)")
    template = insert(template, "PAIR", textwrap.dedent("    " + pair), "    ")

    closer = between(parser, "let closer_or_earlier = |cur: Option<(usize, i64)>, d: i64, ch: usize| ",
                     ";\n    let descend_child")
    for accessor, component in (("data_tag", 0), ("data_line", 1), ("data_col", 2)):
        for node in ("n", "ch"):
            closer = replace_one(closer, f"{accessor}({node})", f"keys[{node}].{component}")
    template = insert(template, "CLOSER", textwrap.dedent("    " + closer), "    ")

    scan = between(parser, "for &ch in &nodes[idx].children {\n                let d = h_ordered_distance(ch);",
                   "\n            }\n            return (l.map(descend_child), r.map(descend_child));")
    scan = "                let d = gaps[ch];\n                proof { assert(d > i64::MIN); }" + scan
    scan = replace_one(scan, "closer_or_earlier(r, d, ch)", "closer_or_earlier(keys, r, d, ch)")
    scan = replace_one(scan, "closer_or_earlier(l, d, ch)", "closer_or_earlier(keys, l, d, ch)")
    # The terminal-box theorem excludes descent. Both maps are identities on terminal children.
    descent = "\n".join(("                    if !nodes[ch].children.is_empty() {",
                           "                        idx = ch;", "                        continue 'hbox;",
                           "                    }"))
    scan = replace_one(scan, descent, "                    proof { assert(i == marker); }")
    return insert(template, "SIDE_SCAN", scan, "        ")


def coordinates_source(template, pdf, parser_library):
    coords = between(pdf, "#[derive(Clone, Copy)]\nstruct SourcePageCoordinates {", "\n}")
    point = between(parser_library, "pub struct InversePoint {", "\n}")
    types = ("#[derive(Clone, Copy)]\nstruct SourcePageCoordinates {" + coords + "\n}\n"
             "pub struct InversePoint {" + point + "\n}")
    template = insert(template, "TYPES", types, "")
    methods = (
        ("FLIP", "    fn flip_y(self, y: f32) -> Result<f32, String> {\n"),
        ("PDF_POINT", "    fn pdf_point(self, x: f32, y_from_top: f32) -> Result<(f32, f32), String> {\n"),
        ("INVERSE_POINT", "    ) -> Result<crate::synctex::InversePoint, String> {\n"),
    )
    for marker, signature in methods:
        body = between(pdf, signature, "\n    }")
        # Model IEEE-754 operations as explicit leaves. Preserve success and failure, omitting error text.
        body = body.replace('Err("original page coordinate is not finite".into())', 'Err(())')
        if marker == "FLIP":
            body = replace_one(body, "self.height - y", "subtract(self.height, y)")
            body = replace_one(body, "!y.is_finite()", "!finite(y)")
            body = replace_one(body, "!flipped.is_finite()", "!finite(flipped)")
        if marker == "PDF_POINT":
            body = replace_one(body, "!x.is_finite()", "!finite(x)")
        if marker == "INVERSE_POINT":
            body = replace_one(body, "crate::synctex::InversePoint", "InversePoint")
        template = insert(template, marker, body, "        ")
    return template


def verify(verus, directory, name, source, mutations):
    path = directory / f"{name}.rs"
    command = [verus, "--edition=2024", "--crate-type=lib", "--no-cheating", "--triggers-mode=silent", str(path)]
    path.write_text(source, encoding="utf-8")
    print(name, flush=True)
    subprocess.run(command, check=True)
    for label, expected, replacement in mutations:
        path.write_text(replace_one(source, expected, replacement), encoding="utf-8")
        attempt = subprocess.run(command, capture_output=True, text=True)
        if attempt.returncode != 1 or not any(message in attempt.stderr for message in (
            "postcondition not satisfied", "precondition not satisfied", "invariant not satisfied", "assertion failed",
        )):
            raise SystemExit(f"No proof failure for {label}:\n{attempt.stderr}")
        print(f"Rejected mutation for {label}.", flush=True)


def main():
    options = argparse.ArgumentParser(description=__doc__)
    options.add_argument("--verus", default="verus")
    options.add_argument("--pdfterm", type=Path, required=True, help="PDFTerm checkout")
    options.add_argument("--negative-controls", action="store_true")
    args = options.parse_args()
    proofs = Path(__file__).resolve().parent
    src = proofs.parent / "src"
    inverse = inverse_source((proofs / "direct_inverse.rs").read_text(), (src / "parser.rs").read_text())
    coordinates = coordinates_source((proofs / "pdf_coordinates.rs").read_text(),
                                     (args.pdfterm / "src/pdf.rs").read_text(), (src / "lib.rs").read_text())
    with tempfile.TemporaryDirectory(prefix="synctex-boundaries-") as tmp:
        directory = Path(tmp)
        inverse_controls = (
            ("retaining both distinct links", "vec![l_idx, r_idx]", "vec![l_idx]"),
            ("zero-gap left selection", "l = Some((ch, 0));", "l = Some((ch, 1));"),
        ) if args.negative_controls else ()
        coordinate_controls = (
            ("original paper Y convention", "let flipped = subtract(self.height, y);",
             "let flipped = subtract(y, self.height);"),
            ("inverse page identity", "            page,\n", "            page: 0,\n"),
        ) if args.negative_controls else ()
        verify(args.verus, directory, "direct_inverse", inverse, inverse_controls)
        verify(args.verus, directory, "pdf_coordinates", coordinates, coordinate_controls)


if __name__ == "__main__":
    main()
