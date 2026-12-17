#!/usr/bin/env python3
"""Check the Rust event transitions and their observable sequence contracts."""
import argparse
import runpy
import tempfile
from pathlib import Path

base = Path(__file__).resolve().parent
adapter = runpy.run_path(str(base / "verify-direct-boundaries.py"))
between, replace, insert = (adapter[k] for k in ("between", "replace_one", "insert"))
src = base.parent / "src"
parser = (src / "parser.rs").read_text()
lib = (src / "lib.rs").read_text()
tex = (src / "tex.rs").read_text()


def check():
    out = (base / "streams.rs").read_text()
    out = insert(out, "ROW_TYPE", "enum FormRow {" + between(parser, "enum FormRow {", "\n}") + "\n}", "")
    row = between(parser, "fn form_row(row: &[u8], depth: &mut usize, known: impl Fn(u32) -> bool) -> FormRow {", "\n}")
    row = replace(row, "let first = row.first().copied();", "")
    row = replace(row, "form_tag(&row[1..])", "decoded")
    for label, start in (
        ("PARSER_ROW", "match form_row(trimmed.as_bytes(), &mut ignored_form_depth, |tag| {"),
        ("SCANNER_ROW", "if let FormRow::Define(tag) = form_row(row, &mut ignored_depth, |tag| {"),
    ):
        known = between(parser, start, "}) {").strip()
        out = insert(out, label, replace(row, "known(tag)", f"({known})"), "    ")
    for label, stmt in (("ADD_FORM", "forms.insert(tag, root);"), ("ADD_TAG", "defined.insert(tag);")):
        if parser.count(stmt) != 1:
            raise SystemExit(f"Missing registration: {stmt}")
        out = insert(out, label, stmt, "        ")
    admission = between(parser, "let mut defined = forms.", ";\n                            if !defined {")
    lookup = between(parser, ".is_some_and(|later| ", ");\n                            }")
    out = insert(out, "ADMIT", "forms." + admission + " || " + lookup, "    ")
    save = between(parser, "let slot = nodes[p_idx].children.len();", "let (refs, sheet)")
    save = ("let slot = nodes[p_idx].children.len();" + save).replace("nodes[p_idx].children", "children")
    out = insert(out, "SAVE", save.strip(), "    ")
    route = between(parser, "refs.push((", "));")
    fields = between(parser, "for (&(", "), in_sheet)")
    out = insert(out, "ROUTE", f"let ({fields}) = ({route});\n    (slot,p_idx)", "    ")
    change = between(parser, "            &mut hboxes,\n        )?;", "\n    }")
    out = insert(out, "REPLACE", replace(change, "nodes[p_idx].children", "children"), "    ")
    mask = between(lib, "fn visible_start(hidden: &[std::ops::Range<usize>], cursor: &mut usize, start: usize) -> bool {", "\n}")
    mask = replace(mask, " <= start {", """ <= start
        invariant spans(hidden@), *old(cursor) <= *cursor, passed(hidden@,*cursor as int,start as int),
        decreases hidden.len() - *cursor,
    {""")
    out = insert(out, "MASK", mask, "    ")
    classify = between(tex, "fn is_word_char(ch: char, in_word: bool, rest: &str) -> bool {", "\n}")
    for old, name in (("ch.is_alphanumeric()", "ch.alpha"), ("is_combining_mark(ch)", "ch.combining"),
                      ("is_spacing_diacritic(ch)", "ch.spacing"),
                      ("rest.chars().next().is_some_and(char::is_alphanumeric)", "next_alpha")):
        classify = replace(classify, old, name)
    out = insert(out, "CLASS", classify, "    ")
    bounds = between(lib, "byte && byte < start + word.len())?;", "        if words[start..end]")
    selected = between(lib, "                .collect(),\n            selected: ", ",\n        })")
    out = insert(out, "WINDOW", replace(bounds, "words.len()", "n") + f"        (start,end,{selected})", "    ")
    scan = between(tex, "let rest = text.get(index + ch.len_utf8()..).unwrap_or_default();", "\n    }\n    result")
    scan = replace(scan, "is_word_char(", "accepted(")
    scan = replace(scan, "result.push((start, &text[start..index]));",
                   "proof { token_valid(a@, start as int, index as int); }")
    out = insert(out, "SCAN", scan, "        ")
    cursor = between(lib, ".position(|(start, word)| ", ")?;")
    out = insert(out, "CURSOR", cursor.replace("*start", "start").replace("word.len()", "length"), "    ")
    length = between(lib, "words[start..end].iter().any(|(_, word)| ", ") {")
    out = insert(out, "LENGTH", replace(length, "word.len()", "length"), "    ")
    call = between(lib, "!tex::has_unescaped_backslash_before(text, *start)\n                && ", "\n        });")
    return replace(out, "/* VISIBLE */", replace(call, "&hidden", "hidden"))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--verus", default="verus")
    cli.add_argument("--negative-controls", action="store_true")
    opts = cli.parse_args()
    controls = (
        ("nested duplicate", "registered.contains_key(&tag) || defined.contains(&tag)", "defined.contains(&tag)"),
        ("admission", "forms.contains_key(&ftag) || later.contains(&ftag)", "forms.contains_key(&ftag)"),
        ("retained position", "let slot = children.len();", "let slot = 0;"),
        ("slot forwarded", "= (slot, p_idx, page, sheet, ftag, fx, fy);", "= (p_idx, slot, page, sheet, ftag, fx, fy);"),
        ("correct sibling", "children[slot] = proxy;", "children[0] = proxy;"),
        ("mask edge", "hidden[*cursor].end <= start", "hidden[*cursor].end < start"),
        ("leading accent", "ch.spacing\n            && (in_word || next_alpha)", "ch.spacing"),
        ("selected context", "(start,end,selected - start)", "(start,end,selected)"),
        ("context bytes", "length > 128", "length >= 128"),
        ("cursor at end", "&& byte < start + length", "&& byte <= start + length"),
    ) if opts.negative_controls else ()
    with tempfile.TemporaryDirectory(prefix="synctex-streams-") as tmp:
        adapter["verify"](opts.verus, Path(tmp), "streams", check(), controls)
