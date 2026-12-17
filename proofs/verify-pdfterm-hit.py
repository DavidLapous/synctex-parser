#!/usr/bin/env python3
"""Verify the executable pieces of the PDFTerm direct-hit proof boundary."""
import argparse
from pathlib import Path
import re
import runpy
import tempfile
import textwrap


def struct(source, name):
    results = re.findall(rf"(?m)^(?:pub(?:\(crate\))? )?struct {name} \{{\n[^{{}}]*^\}}", source)
    if len(results) != 1:
        raise SystemExit(f"Could not identify {name}")
    return results[0]


def frames_source(template, pdf, library, adapter):
    between, insert, replace = (adapter[name] for name in ("between", "insert", "replace_one"))
    types = struct(library, "SearchRect") + "\n" + struct(pdf, "PageLinkRect") + "\ntype PixelRect = PageLinkRect;"
    template = insert(template, "TYPES", types, "")
    forward = between(pdf, ") -> Option<(i32, i32, i32, i32)> {\n    if ![bounds.left, bounds.right, bounds.top, bounds.bottom]", "\n}\n")
    forward = "    if ![bounds.left, bounds.right, bounds.top, bounds.bottom]" + forward
    forward = replace(forward, "![bounds.left, bounds.right, bounds.top, bounds.bottom]\n        .into_iter()\n        .all(f32::is_finite)",
                      "!(finite(bounds.left) && finite(bounds.right) && finite(bounds.top) && finite(bounds.bottom))")
    inverse = between(pdf, "fn page_cell_bounds(page: &PdfPage, config: &PdfRenderConfig, cell: PixelRect) -> Option<PdfRect> {\n", "\n}\n")
    for source, tag in ((forward, "FORWARD"), (inverse, "INVERSE")):
        setup, corners_and_rest = source.split("    for (x, y) in ", 1)
        corners, steps_and_rest = corners_and_rest.split(" {\n", 1)
        step, final = steps_and_rest.split("\n    }\n", 1)
        if tag == "FORWARD":
            step = replace(step, "page\n            .points_to_pixels(PdfPoints::new(x), PdfPoints::new(y), config)\n            .ok()?",
                           "observed_device(trace[i], (x, y))?")
        else:
            setup = replace(setup, "f32::INFINITY", "initial_low()")
            setup = replace(setup, "f32::NEG_INFINITY", "initial_high()")
            step = replace(step, "let (x, y) = page.pixels_to_points(x as i32, y as i32, config).ok()?;",
                           "let (x, y) = observed_paper(trace[i], (x as i32, y as i32))?;")
            for name, operator, call, axis in (("left", "min", "lower", "x"), ("right", "max", "higher", "x"),
                                               ("bottom", "min", "lower", "y"), ("top", "max", "higher", "y")):
                step = replace(step, f"{name}.{operator}({axis}.value)", f"{call}({name}, {axis})")
            final = replace(final, "PdfRect::new_from_values(bottom, left, top, right)", "(bottom, left, top, right)")
        if tag == "FORWARD":
            # Expand the four literal iterations rather than depending on a view of an
            # executable array of floating-point tuples in the verifier.
            pairs = re.findall(r"\([^()]+\)", corners)
            if len(pairs) != 4 or re.sub(r"[\s,\[\]]", "", corners) != re.sub(r"[\s,]", "", "".join(pairs)):
                raise SystemExit("Page corners are no longer four literal pairs")
            blocks = []
            for i, pair in enumerate(pairs):
                blocks.append("\n".join((
                    "{", f"    let i: usize = {i};", f"    let (x, y) = {pair};",
                    "    let ghost prior = (left as int,right as int,top as int,bottom as int);",
                    textwrap.indent(textwrap.dedent(step).replace("top = top.min(y);", f"top = top.min(y); // corner {i}"), "    "),
                    "    proof {", "        let all = pixel_numbers(trace@);",
                    "        assert(all[i as int] == (x as int,y as int));",
                    "        add_extrema(all, i as int, prior.0, prior.1, prior.2, prior.3);",
                    "        assert(extrema(all, i + 1, left as int, right as int, top as int, bottom as int));",
                    "    }", "}",
                )))
            template = insert(template, "FORWARD_START", setup, "    ")
            template = insert(template, "FORWARD_STEPS", "\n".join(blocks), "    ")
        else:
            template = insert(template, "INVERSE_START", setup + "    let corners = " + corners + ";", "    ")
            template = insert(template, "INVERSE_STEP", step, "        ")
        template = insert(template, f"{tag}_END", final, "    ")
    return template


def chain_source(proofs, pdf, navigation, library, parser, direct, adapter):
    between, insert, replace = (adapter[name] for name in ("between", "insert", "replace_one"))
    quantizer = between(parser, "fn quantized_point(parsed: &ParsedSynctex, point: InversePoint) -> io::Result<(i64, i64)> {\n", "\n}\n")
    atoms = (
        ("(f64::from(point.x) - parsed.x_off) / parsed.unit", "scale(point.x, parsed.x_off, parsed.unit)"),
        ("(f64::from(point.y_from_top) - parsed.y_off) / parsed.unit", "scale(point.y_from_top, parsed.y_off, parsed.unit)"),
        ("!raw_h.is_finite()", "!finite_raw(raw_h)"),
        ("!raw_v.is_finite()", "!finite_raw(raw_v)"),
        ("raw_h < f64::from(i32::MIN)", "below_i32(raw_h)"),
        ("raw_v < f64::from(i32::MIN)", "below_i32(raw_v)"),
        ("raw_h > f64::from(i32::MAX)", "above_i32(raw_h)"),
        ("raw_v > f64::from(i32::MAX)", "above_i32(raw_v)"),
        ("i64::from(raw_h as i32)", "raw_integer(raw_h)"),
        ("i64::from(raw_v as i32)", "raw_integer(raw_v)"),
        ('Err(invalid_input(\n            "SyncTeX inverse query point out of scaled-point range",\n        ))', "Err(())"),
    )
    for actual, model in atoms:
        quantizer = replace(quantizer, actual, model)
    comments = runpy.run_path(str(proofs / "verify-source-positions.py"))["verification_input"]
    coordinates = adapter["coordinates_source"]((proofs / "pdf_coordinates.rs").read_text(), pdf, library)
    chain = insert((proofs / "pdfterm_round_trip.rs").read_text(), "QUANTIZED_POINT", quantizer, "    ")
    worker = between(pdf, "WorkerTask::Command(WorkerCommand::PagePoint {", "WorkerTask::Command(WorkerCommand::Flash {")
    # Extract the raw pixel observation's argument order and the production inverse-point call.
    pixel_args = between(worker, ".pixels_to_points(", ", &config)")
    point_args = between(worker, "synctex: coordinates.inverse_point(\n", ")?,")
    point_args = textwrap.dedent(point_args).replace("pdf_x.value", "pdf_x").replace("pdf_y.value", "pdf_y").strip()
    click = f"let (pdf_x, pdf_y) = observed_click(reply, {pixel_args})?;\ncoordinates.inverse_point(\n{point_args}\n)"
    chain = insert(chain, "WORKER_POINT", click, "    ")
    selectors = (proofs.parent / "src/selectors.rs").read_text()
    selectors = re.sub(r"\bfinite\(", "selector_finite(", selectors)
    types = "\n".join(struct(library, name) for name in ("SourceLocation", "InverseResolution", "SearchRect", "ForwardCandidate"))
    parser_proofs = comments(direct + "\n" + selectors, types, (proofs / "selectors.rs").read_text())
    # Specialize the production Option chain to its two supplied lookup results. Keep
    # the exact production precision predicate and match, including the raw error.
    route_start = "            let glyph = word\n"
    route = route_start + between(navigation, route_start, "\n        };")
    prefix = "            let glyph = word\n                .and(self.click.glyph)\n                .and_then(|glyph| resolve(glyph).ok())\n                .filter(|result| "
    if not route.startswith(prefix):
        raise SystemExit("Could not identify the production glyph lookup chain")
    predicate, match = route[len(prefix):].split(");\n", 1)
    specialize = "\n".join((
        "let glyph = match (word, glyph_point, glyph_answer) {",
        f"    (Some(_), Some(_), Ok(result)) if {predicate} => Some(result),",
        "    _ => None,", "};", "let chosen = " + textwrap.dedent(match).replace("resolve(point)?", "raw_answer?"),
        ";", "Ok(chosen)",
    ))
    attestation = insert((proofs / "pdfterm_attestation.rs").read_text(), "GLYPH_BRANCH", specialize, "    ")
    return coordinates + parser_proofs + chain + attestation


def main():
    options = argparse.ArgumentParser(description=__doc__)
    options.add_argument("--verus", default="verus")
    options.add_argument("--pdfterm", type=Path, required=True)
    options.add_argument("--negative-controls", action="store_true")
    args = options.parse_args()
    proofs = Path(__file__).resolve().parent
    adapter = runpy.run_path(str(proofs / "verify-direct-boundaries.py"))
    library = (proofs.parent / "src/lib.rs").read_text()
    pdf = (args.pdfterm / "src/pdf.rs").read_text()
    frames = frames_source((proofs / "pdf_frames.rs").read_text(), pdf, library, adapter)
    controls = (
        ("forward corner traversal", "let (x, y) = (bounds.right, bounds.bottom);", "let (x, y) = (bounds.left, bounds.bottom);"),
        ("forward top extremum", "top = top.min(y); // corner 3", "top = top.max(y); // corner 3"),
        ("device corner traversal", "(cell.right, cell.bottom),", "(cell.right, cell.top),"),
        ("inverse PDF rectangle convention", "Some((bottom, left, top, right))", "Some((top, left, bottom, right))"),
    ) if args.negative_controls else ()
    with tempfile.TemporaryDirectory(prefix="pdfterm-hit-proof-") as directory:
        adapter["verify"](args.verus, Path(directory), "pdf_frames", frames, controls)
        parser = (proofs.parent / "src/parser.rs").read_text()
        direct = (proofs.parent / "src/direct_sheet.rs").read_text().replace("#[cfg(test)]\n", "")
        navigation = (args.pdfterm / "src/navigation.rs").read_text()
        chain = chain_source(proofs, pdf, navigation, library, parser, direct, adapter)
        chain_controls = (
            ("vertical sidecar offset", "scale(point.y_from_top, parsed.y_off, parsed.unit)",
             "scale(point.y_from_top, parsed.x_off, parsed.unit)"),
            ("quantized vertical axis", "raw_integer(raw_v)", "raw_integer(raw_h)"),
            ("worker device axis order", "observed_click(reply, x as i32, y as i32)",
             "observed_click(reply, y as i32, x as i32)"),
            ("glyph precision gate", "if result.location.precise => Some(result)", "if true => Some(result)"),
        ) if args.negative_controls else ()
        adapter["verify"](args.verus, Path(directory), "pdfterm_round_trip", chain, chain_controls)


if __name__ == "__main__":
    main()
