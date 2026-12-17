#!/usr/bin/env python3
"""Verify the production direct-record owner gate and published source fields."""
import argparse
from pathlib import Path
import re
import subprocess
import tempfile
import textwrap


def between(source, first, last):
    if source.count(first) != 1:
        raise SystemExit(f"Could not identify source fragment {first!r}")
    _, _, tail = source.partition(first)
    body, boundary, _ = tail.partition(last)
    if not boundary:
        raise SystemExit(f"Could not find closing source boundary {last!r}")
    return first + body


def struct_item(source, name):
    items = re.findall(rf"(?m)^(?:pub )?struct {name} \{{\n[^{{}}]+?^\}}", source)
    if len(items) != 1:
        raise SystemExit(f"Could not uniquely find {name}")
    return items[0]


def verification_source(parser, library):
    # The proof models exactly the node fields this gate reads. The caller supplies
    # its arena's owner kinds and valid parent indices.
    owner = between(parser, "            let owner = marker.parent?;\n",
                    "            let input = *latest.get(&marker.tag)?;")
    owner = textwrap.dedent(owner).replace("nodes[owner].kind", "kinds[owner]").replace("sheet.page", "page")
    # The public projection reads the declaration index selected by the caller.
    publish = between(parser, "            let (input_tag, spelling) = &parsed.inputs[evidence.input];\n",
                      "\n        })\n        .collect())")
    publish = textwrap.dedent(publish).replace("&parsed.inputs[evidence.input]", "&inputs[evidence.input]")
    publish = publish.replace("sheet.page", "page").replace("spelling.trim().to_owned()", "trimmed_owned(spelling)")
    return "\n".join((
        """use vstd::prelude::*;
verus! {
#[verus::trusted]
uninterp spec fn trim(value: Seq<char>) -> Seq<char>;

#[verus::trusted]
#[verifier::external_body]
fn trimmed_owned(value: &str) -> (out: String)
    ensures out@ == trim(value@),
{
    value.trim().to_owned()
}

struct Marker {
    parent: Option<usize>,
    kind: u8,
    target: Option<usize>,
    page: u32,
}

fn direct_owner(marker: &Marker, page: u32, kinds: &[u8]) -> (out: Option<usize>)
    requires marker.parent matches Some(owner) ==> owner < kinds.len(),
    ensures out == match marker.parent {
        Some(owner) if marker.kind == b'x' && marker.target.is_none() && marker.page == page
            && kinds@[owner as int] == b'(' => Some(owner),
        _ => None,
    },
{""",
        textwrap.indent(owner.rstrip(), "    "),
        "    Some(owner)\n}\n",
        struct_item(parser, "DirectEvidence"),
        struct_item(library, "DirectOccurrence"),
        """
fn publish_direct(page: u32, evidence: DirectEvidence, inputs: &[(u32, String)]) -> (out: DirectOccurrence)
    requires evidence.input < inputs.len(),
    ensures out.page == page,
        out.occurrence == evidence.occurrence,
        out.input_tag == inputs@[evidence.input as int].0,
        out.file@ == trim(inputs@[evidence.input as int].1@),
        out.line == evidence.line,
        out.compiler_column == evidence.compiler_column,
{""",
        textwrap.indent(publish, "    "),
        "}\n}\n",
    ))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verus", default="verus")
    parser.add_argument("--negative-controls", action="store_true")
    args = parser.parse_args()
    src = Path(__file__).resolve().parents[1] / "src"
    proof = verification_source((src / "parser.rs").read_text(), (src / "lib.rs").read_text())
    mutations = (
        ("effective x record kind", "if marker.kind != b'x'", "if marker.kind != b'k'"),
        ("published compiler line", "line: evidence.line,", "line: 0,"),
        ("preserved occurrence identity", "occurrence: evidence.occurrence,", "occurrence: 0,"),
    ) if args.negative_controls else ()
    with tempfile.TemporaryDirectory(prefix="synctex-direct-projection-") as tmp:
        path = Path(tmp) / "projection.rs"
        command = [args.verus, "--edition=2024", "--crate-type=lib", "--no-cheating", "--triggers-mode=silent", str(path)]
        path.write_text(proof, encoding="utf-8")
        subprocess.run(command, check=True)
        for label, old, new in mutations:
            if proof.count(old) != 1:
                raise SystemExit(f"Cannot uniquely locate {label} mutation")
            path.write_text(proof.replace(old, new, 1), encoding="utf-8")
            mutant = subprocess.run(command, capture_output=True, text=True)
            if mutant.returncode != 1 or "postcondition not satisfied" not in mutant.stderr:
                raise SystemExit(f"No proof failure for {label}:\n{mutant.stderr}")
            print(f"Rejected mutation for {label}.")


if __name__ == "__main__":
    main()
