#!/usr/bin/env python3
"""Verify source positions and navigation selectors without a Cargo dependency."""
import argparse
from pathlib import Path
import re
import subprocess
import tempfile


def verification_input(source: str, location: str, lemmas: str) -> str:
    source = re.sub(
        r"->\s*(?P<type>(?:(?!->)[^{}\n])+?)\s*/\*verus-result (?P<name>\w+)\*/",
        r"-> (\g<name>: \g<type>)",
        source,
    )
    source = re.sub(r"(?m)^use crate::(?:SourceLocation|\{[^{}]+\});\n", "", source)
    annotated = re.sub(r"/\*verus\b(.*?)\*/", r"\1", source, flags=re.S)
    return (
        "use vstd::prelude::*;\n"
        "use vstd::std_specs::cmp::OrdSpec;\n"
        "use vstd::std_specs::iter::IteratorSpec;\n"
        "use vstd::string::StringSliceAdditionalSpecFns;\n"
        "use vstd::utf8::*;\n"
        "verus! {\n"
        + location
        + "\n"
        + annotated
        + "\n"
        + lemmas
        + "\n}\n"
    )


# Each mutation changes only an executable token sequence in a temporary copy.
NEGATIVE_CONTROLS = (
    ("interval predecessor", "key(&values[base]) <= target", "key(&values[base]) < target"),
    ("touching intervals", "ranges[index].start <= ranges[count - 1].end",
     "ranges[index].start < ranges[count - 1].end"),
    ("LF successor", "starts.push(i + 1);", "starts.push(i);"),
    ("byte priority", "bytes == requested || scalars == requested", "scalars == requested"),
    ("UTF-16 base", "target.column = utf16 + 1;", "target.column = utf16;"),
    ("mask byte width", "append_spaces(&mut blanked, count);", "append_spaces(&mut blanked, 1);"),
    ("masking LF", "if ch.is_alphanumeric() {", "if ch.is_alphanumeric() || ch == '\\n' {"),
    ("forward area precedence", "if width && height {", "if width || height {"),
    ("delivered forward index", "match candidates.get(proposed) {", "match candidates.get(anchor) {"),
    ("forward anchor fallback", "None => &candidates[anchor],", "None => &candidates[0],"),
    ("precise conflict", "return Err(InverseAmbiguity::PrecisePositions);", "return Ok(reference);"),
    ("opposing word tie", "tied = true;", "tied = false;"),
    ("strict ambiguity rejection", "Err(reason) if best_guess =>", "Err(reason) if !best_guess =>"),
    ("refinement file admission", "target.file == anchor.file", "target.file != anchor.file"),
    ("precise byte transfer", "target.byte_column = byte;", "target.byte_column = 0;"),
)


def reject_mutations(command: list[str], proof: Path, source: str, location: str, lemmas: str) -> None:
    proof_failures = ("assertion failed", "invariant not satisfied", "postcondition not satisfied",
                      "precondition not satisfied")
    for name, original, mutation in NEGATIVE_CONTROLS:
        if source.count(original) != 1:
            raise SystemExit(f"Could not locate the executable code for the {name} control.")
        proof.write_text(
            verification_input(source.replace(original, mutation, 1), location, lemmas), encoding="utf-8",
        )
        result = subprocess.run(command, capture_output=True, text=True)
        if result.returncode != 1 or not any(reason in result.stderr for reason in proof_failures):
            print(result.stderr.strip())
            raise SystemExit(f"The verifier did not report a proof failure for {name}.")
        print(f"Rejected mutation for {name}.")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verus", default="verus", help="path to the Verus executable")
    parser.add_argument("--negative-controls", action="store_true", help="reject temporary code mutations")
    args = parser.parse_args()

    root = Path(__file__).resolve().parents[1]
    modules = ("source_positions.rs", "selectors.rs")
    source = "\n".join((root / "src" / name).read_text(encoding="utf-8") for name in modules)
    lemmas = "\n".join((root / "proofs" / name).read_text(encoding="utf-8") for name in modules)
    library = (root / "src/lib.rs").read_text(encoding="utf-8")
    definitions = []
    for name in ("SourceLocation", "InverseResolution", "SearchRect", "ForwardCandidate", "InversePoint"):
        matches = re.findall(rf"(?m)^pub struct {name} \{{\n[^{{}}]*^\}}", library)
        if len(matches) != 1:
            raise SystemExit(f"Could not read the production {name} declaration.")
        definitions.append(matches[0])
    declarations = "\n".join(definitions)
    with tempfile.TemporaryDirectory(prefix="synctex-verus-") as directory:
        proof = Path(directory) / "source_positions.rs"
        proof.write_text(verification_input(source, declarations, lemmas), encoding="utf-8")
        command = [args.verus, "--crate-type=lib", "--edition=2024", "--no-cheating",
                   "--triggers-mode=silent", str(proof)]
        result = subprocess.run(command)
        if result.returncode:
            raise SystemExit(result.returncode)
        if args.negative_controls:
            reject_mutations(command, proof, source, declarations, lemmas)


if __name__ == "__main__":
    main()
