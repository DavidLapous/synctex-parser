use super::{
    DirectOccurrence, InversePoint, ParsedSynctex, direct_occurrences_in_doc,
    inverse_candidates_in_doc, parse_synctex_document_with_options, quantized_point,
};
use crate::direct_sheet::{DirectRecord, Point, collect_direct, direct_anchors};
use crate::{Operation, resolve_inverse_direct};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug)]
struct Row {
    tag: usize,
    line: i64,
    column: i64,
    rect: [i64; 4],
    visible: [i64; 4],
    mark: (i64, i64),
}

const ORDINARY: Row = Row {
    tag: 1,
    line: 2,
    column: 3,
    rect: [1, 4, 1, 3],
    visible: [1, 4, 1, 3],
    mark: (2, 3),
};
const ROWS: [Row; 8] = [
    ORDINARY,
    Row { tag: 2, ..ORDINARY }, // Alternate spelling of the same file.
    Row { tag: 3, ..ORDINARY }, // Different file, otherwise equal anchor and extent.
    Row {
        line: 4,
        ..ORDINARY
    },
    Row {
        column: 5,
        ..ORDINARY
    },
    Row {
        mark: (4, 3),
        ..ORDINARY
    }, // Closed edge and same-line cross-anchor query.
    Row {
        rect: [0, 3, 0, 2],
        visible: [0, 3, 0, 2],
        mark: (2, 2),
        ..ORDINARY
    }, // Overlapping region, different vertical marker.
    Row {
        column: 1,
        rect: [0, 2, 2, 4],
        visible: [0, 2, 2, 5],
        mark: (0, 5),
        ..ORDINARY
    }, // Missing column key and expanded bottom edge.
];

type Key = (PathBuf, i64, Option<i64>);

struct Fixture {
    _dir: tempfile::TempDir,
    inputs: Vec<PathBuf>,
    canonical: Vec<PathBuf>,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::write(root.join("a.tex"), "riva\nglor\nswel\nthess\n").unwrap();
        fs::write(root.join("b.tex"), "thess\nriva\nglor\nswel\n").unwrap();
        fs::create_dir(root.join("subdir")).unwrap();
        let inputs = vec![
            root.join("a.tex"),
            root.join("subdir/../a.tex"),
            root.join("b.tex"),
        ];
        // The declaration fixes the alias relationship before any parser output is read.
        let canonical = vec![root.join("a.tex"), root.join("a.tex"), root.join("b.tex")];
        assert_ne!(inputs[0], inputs[1]);
        assert_eq!(canonical[0], canonical[1]);
        assert_ne!(canonical[0], canonical[2]);
        Self {
            _dir: dir,
            inputs,
            canonical,
        }
    }

    fn sidecar(&self, rows: &[Row]) -> String {
        let mut source = String::from("SyncTeX Version:1\n");
        // The later declaration for tag 1 must supersede this spelling.
        writeln!(source, "Input:1:{}", self.inputs[2].display()).unwrap();
        for (i, path) in self.inputs.iter().enumerate() {
            writeln!(source, "Input:{}:{}", i + 1, path.display()).unwrap();
        }
        source.push_str("Output:pdf\nMagnification:1000\nUnit:1\nX Offset:0\nY Offset:0\nContent:\n{1\n[1,1:0,0:20,20,0\n");
        for &Row {
            tag,
            line,
            column,
            rect: [left, right, top, bottom],
            mark: (h, v),
            ..
        } in rows
        {
            // The owner link is distinct. Taking it instead of the marker link must fail.
            writeln!(
                source,
                "(1,1:{left},{bottom}:{},{},0",
                right - left,
                bottom - top
            )
            .unwrap();
            writeln!(source, "x{tag},{line},{column}:{h},{v}\n)").unwrap();
        }
        writeln!(source, "]\n}}1\nPostamble:\nCount:{}", 2 + 3 * rows.len()).unwrap();
        source
    }

    fn parse(&self, rows: &[Row]) -> ParsedSynctex {
        parse_synctex_document_with_options(self.sidecar(rows).as_bytes(), true, Some(1), None)
            .unwrap()
    }

    /// Checks the parsed sheet against its declared rows and returns each row's marker node.
    fn markers(&self, parsed: &ParsedSynctex, rows: &[Row]) -> Vec<usize> {
        let [sheet] = parsed.sheet_list.as_slice() else {
            panic!("fixture must parse to one sheet");
        };
        assert_eq!(sheet.page, 1);
        assert_eq!(sheet.hboxes.len(), rows.len());
        let nodes = &parsed.nodes;
        (sheet.hboxes.iter().zip(rows))
            .map(|(&box_index, row)| {
                let owner = &nodes[box_index];
                assert_eq!(owner.kind, b'(');
                let [left_boundary, marker_index, right_boundary] = owner.children[..] else {
                    panic!("fixture box must contain one marker and its generated boundaries");
                };
                assert_eq!(nodes[left_boundary].kind, b'b');
                assert_eq!(nodes[right_boundary].kind, b'b');
                let marker = &nodes[marker_index];
                assert_eq!(marker.kind, b'x');
                assert_eq!(marker.parent, Some(box_index));
                assert!(marker.children.is_empty() && marker.target.is_none());
                assert_eq!(owner.data_box_v(), row.visible);
                assert_eq!((marker.h, marker.v), row.mark);
                assert_eq!(marker.link(), (row.tag as u32, row.line, row.column));
                marker_index
            })
            .collect()
    }

    /// The occurrence a row's marker must produce, from the declarations alone.
    fn declared(&self, row: Row, occurrence: usize) -> DirectOccurrence {
        DirectOccurrence {
            page: 1,
            occurrence,
            input_tag: row.tag as u32,
            file: self.inputs[row.tag - 1].display().to_string(),
            line: row.line as u32,
            compiler_column: (row.column >= 2).then_some(row.column as usize),
        }
    }

    // Oracle over fixture declarations. It never reads the parsed arena, the scan predicate, or the scan output.
    fn reference(&self, rows: &[Row], q: (i64, i64)) -> (Vec<usize>, BTreeSet<Key>) {
        let mut occurrences = Vec::new();
        let mut keys = BTreeSet::new();
        for (i, row) in rows.iter().enumerate() {
            let [a, b, c, d] = row.visible;
            let horizontal = a..=b;
            let vertical = c..=d;
            if row.mark == q && horizontal.contains(&q.0) && vertical.contains(&q.1) {
                occurrences.push(i);
                keys.insert((
                    self.canonical[row.tag - 1].clone(),
                    row.line,
                    (row.column >= 2).then_some(row.column),
                ));
            }
        }
        (occurrences, keys)
    }
}

/// Canonical file, line and column keys of returned occurrences, through the filesystem.
fn keys(found: &[DirectOccurrence]) -> BTreeSet<Key> {
    found
        .iter()
        .map(|occurrence| {
            (
                Path::new(&occurrence.file).canonicalize().unwrap(),
                i64::from(occurrence.line),
                occurrence.compiler_column.map(|column| column as i64),
            )
        })
        .collect()
}

fn for_ranked(query: (i64, i64), page: u32) -> InversePoint {
    // A quarter of a scaled point above the intended integer lands inside its truncation cell.
    let bp = |coord| ((coord as f64 + 0.25) / 65781.76) as f32;
    InversePoint {
        page,
        x: bp(query.0),
        y_from_top: bp(query.1),
        page_height_pt: 792.0,
    }
}

// Check that the chosen fractional fixture coordinates round into the intended raw cells.
fn fixture_point(parsed: &ParsedSynctex, point: InversePoint) -> Point {
    let raw =
        |coordinate, offset| i64::from(((f64::from(coordinate) - offset) / parsed.unit) as i32);
    Point {
        h: raw(point.x, parsed.x_off),
        v: raw(point.y_from_top, parsed.y_off),
    }
}

fn direct(parsed: &ParsedSynctex, query: (i64, i64)) -> Vec<DirectOccurrence> {
    let point = for_ranked(query, 1);
    assert_eq!(
        fixture_point(parsed, point),
        Point {
            h: query.0,
            v: query.1
        }
    );
    direct_occurrences_in_doc(parsed, point).unwrap()
}

#[test]
fn exhaustive_small_sheets_match_the_independent_reference() {
    let fixture = Fixture::new();
    let mut sheets = 0;
    let mut queries = 0;
    // All ordered lists, including constant lists, permutations, and the empty list.
    for size in 0..=3 {
        for encoded in 0..ROWS.len().pow(size) {
            let mut digits = encoded;
            let rows: Vec<_> = (0..size)
                .map(|_| {
                    let next = ROWS[digits % ROWS.len()];
                    digits /= ROWS.len();
                    next
                })
                .collect();
            let parsed = fixture.parse(&rows);
            let markers = fixture.markers(&parsed, &rows);
            for h in 0..=5 {
                for v in 0..=5 {
                    let (expected, expected_keys) = fixture.reference(&rows, (h, v));
                    let expected: Vec<_> = (expected.iter())
                        .map(|&row| fixture.declared(rows[row], markers[row]))
                        .collect();
                    let found = direct(&parsed, (h, v));
                    assert_eq!(found, expected, "sheet {rows:?}, q=({h},{v})");
                    assert_eq!(keys(&found), expected_keys);
                    queries += 1;
                }
            }
            assert!(
                direct_occurrences_in_doc(&parsed, for_ranked((2, 3), 2))
                    .unwrap()
                    .is_empty()
            );
            sheets += 1;
        }
    }
    assert_eq!((sheets, queries), (585, 21_060));
}

#[test]
fn ranked_inverse_and_direct_occurrences_have_distinct_contracts() {
    let fixture = Fixture::new();
    let other = Row {
        line: 4,
        ..ORDINARY
    };
    let lines = |found: Vec<DirectOccurrence>| -> Vec<i64> {
        found.iter().map(|found| i64::from(found.line)).collect()
    };
    for rows in [[ORDINARY, other], [other, ORDINARY]] {
        let parsed = fixture.parse(&rows);
        let query = (2, 3);
        let point = for_ranked(query, 1);
        assert_eq!(lines(direct(&parsed, query)), [rows[0].line, rows[1].line]);
        let ranked = inverse_candidates_in_doc(&parsed, point).unwrap();
        assert_eq!(ranked.len(), 1);
        assert_eq!(i64::from(ranked[0].line), rows[0].line);

        let far = for_ranked((5, 5), 1);
        assert!(direct(&parsed, (5, 5)).is_empty());
        assert!(!inverse_candidates_in_doc(&parsed, far).unwrap().is_empty());
        assert!(
            inverse_candidates_in_doc(&parsed, for_ranked(query, 2))
                .unwrap()
                .is_empty()
        );
    }

    // The ranked horizontal zero-gap rule can choose the marker above its exact raw cell.
    let parsed = fixture.parse(&[ORDINARY]);
    let above = for_ranked((2, 2), 1);
    assert!(direct(&parsed, (2, 2)).is_empty());
    let ranked = inverse_candidates_in_doc(&parsed, above).unwrap();
    assert_eq!(ranked.len(), 1);
    assert_eq!(i64::from(ranked[0].line), ORDINARY.line);
}

#[test]
fn supplied_records_keep_owner_geometry_and_every_occurrence() {
    let marker = Point { h: 3, v: 1 };
    let record = |anchor, extent| DirectRecord {
        anchor,
        extent,
        marker,
    };
    let foreign = record('f', [0, 2, 0, 2]);
    assert!(collect_direct(&[foreign], marker).is_empty());
    assert!(direct_anchors(&[foreign], marker).is_empty());
    // Two occurrences can share one anchor, and each is reported in order.
    let records = [
        record('p', [3, 3, 1, 1]),
        foreign,
        record('q', [0, 4, 0, 2]),
        record('p', [3, 5, 0, 1]),
    ];
    assert_eq!(collect_direct(&records, marker), [0, 2, 3]);
    assert_eq!(direct_anchors(&records, marker), ['p', 'q', 'p']);
}

/// One sheet whose markers all sit at (5, 5) except the form's, which its proxy moves there.
const SCOPE: &str = "SyncTeX Version:1\nInput:1:zorb.tex\nInput:2:  plim.tex \n\
    Input:3:gone.tex\nInput:3:  \nOutput:pdf\nMagnification:1000\nUnit:1\nX Offset:0\n\
    Y Offset:0\nContent:\n{1\n[1,1:0,0:20,20,0\n(1,1:0,10:20,10,0\nx1,2,3:5,5\nx1,4,0:5,5\n\
    (1,6:0,8:20,4,0\nx2,7,9:5,5\nx3,8:5,5\n)\ng1,10,4:5,5\nx1,11,5:5,5\nx9,12,2:5,5\n\
    x1,0,2:5,5\n)\nx1,13,2:5,5\nf1:5,5\n]\nx1,16,2:5,5\n}1\n<1\n(1,14:0,10:20,10,0\n\
    x1,15,2:0,10\n)\n>\nPostamble:\nCount:24\n";

#[test]
fn parsed_markers_keep_their_scope_and_effective_links() {
    let parsed =
        parse_synctex_document_with_options(SCOPE.as_bytes(), true, Some(1), None).unwrap();
    let found = direct(&parsed, (5, 5));
    // Markers opening a box take the next inner box's link. Undeclared, blank-shadowed and
    // line-zero links, vertical and sheet owners, and form proxies are out of scope.
    let sources: Vec<_> = (found.iter())
        .map(|o| (o.input_tag, o.file.as_str(), o.line, o.compiler_column))
        .collect();
    assert_eq!(
        sources,
        [
            (1, "zorb.tex", 6, None),
            (1, "zorb.tex", 6, None),
            (2, "plim.tex", 7, Some(9)),
            (1, "zorb.tex", 11, Some(5)),
        ]
    );
    assert!(
        found
            .windows(2)
            .all(|pair| pair[0].occurrence < pair[1].occurrence)
    );
    for occurrence in &found {
        let marker = &parsed.nodes[occurrence.occurrence];
        assert_eq!((marker.kind, marker.h, marker.v), (b'x', 5, 5));
        assert_eq!(occurrence.page, 1);
    }
    // The excluded proxy and form markers are present where a missing check would admit them.
    let markers = |page: u32, h: i64, v: i64| {
        (parsed.nodes.iter())
            .filter(|n| (n.kind, n.page, n.h, n.v) == (b'x', page, h, v))
            .count()
    };
    assert_eq!(markers(1, 5, 5), 10);
    assert_eq!(markers(0, 0, 10), 1);
    assert!(direct(&parsed, (0, 10)).is_empty());
}

#[test]
fn an_inverted_owner_extent_supports_no_marker() {
    // A negative height leaves the marker's owner with its visible top below its bottom.
    let sidecar = "SyncTeX Version:1\nInput:1:zorb.tex\nOutput:pdf\nMagnification:1000\nUnit:1\n\
        X Offset:0\nY Offset:0\nContent:\n{1\n[1,1:0,0:40,40,0\n(1,1:0,10:20,-3,0\nx1,2,2:5,12\n)\n\
        (1,3:0,30:20,3,0\nx1,4,2:5,29\n)\n]\n}1\nPostamble:\nCount:9\n";
    let parsed =
        parse_synctex_document_with_options(sidecar.as_bytes(), true, Some(1), None).unwrap();
    let owner = parsed.sheet_list[0].hboxes[0];
    assert_eq!(parsed.nodes[owner].data_box_v(), [0, 20, 12, 10]);
    assert!(direct(&parsed, (5, 12)).is_empty());
    assert_eq!(direct(&parsed, (5, 29))[0].line, 4);
}

#[test]
fn sheet_selection_and_quantization_follow_ranked_search() {
    let fixture = Fixture::new();
    let sheet = fixture.sidecar(&[ORDINARY]);
    let parsed = fixture.parse(&[ORDINARY]);
    let negative = InversePoint {
        x: (-40.25 * parsed.unit) as f32,
        y_from_top: (-18.75 * parsed.unit) as f32,
        ..for_ranked((2, 3), 1)
    };
    assert_eq!(quantized_point(&parsed, negative).unwrap(), (-40, -18));

    // Adjacent f32 coordinates can skip one or more raw cells.
    let lower = InversePoint {
        x: 512.0,
        ..for_ranked((2, 3), 1)
    };
    let upper = InversePoint {
        x: lower.x.next_up(),
        ..lower
    };
    let (low_cell, _) = quantized_point(&parsed, lower).unwrap();
    let (high_cell, _) = quantized_point(&parsed, upper).unwrap();
    let skipped = low_cell + 1;
    assert!(skipped < high_cell);
    let rect = [low_cell, high_cell, 1, 3];
    let unreachable = fixture.parse(&[Row {
        rect,
        visible: rect,
        mark: (skipped, 3),
        ..ORDINARY
    }]);
    assert!(
        unreachable
            .nodes
            .iter()
            .any(|node| (node.kind, node.h, node.v) == (b'x', skipped, 3))
    );
    assert!(
        direct_occurrences_in_doc(&unreachable, lower)
            .unwrap()
            .is_empty()
    );
    assert!(
        direct_occurrences_in_doc(&unreachable, upper)
            .unwrap()
            .is_empty()
    );

    let distant = InversePoint {
        x: 1.0e30,
        ..for_ranked((2, 3), 1)
    };
    let direct_error = direct_occurrences_in_doc(&parsed, distant).unwrap_err();
    let ranked_error = inverse_candidates_in_doc(&parsed, distant).unwrap_err();
    assert_eq!(direct_error.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(direct_error.to_string(), ranked_error.to_string());
    // An absent sheet is empty before the point is quantized.
    let absent = InversePoint { page: 2, ..distant };
    assert!(
        direct_occurrences_in_doc(&parsed, absent)
            .unwrap()
            .is_empty()
    );
    assert!(
        inverse_candidates_in_doc(&parsed, absent)
            .unwrap()
            .is_empty()
    );

    // A second sheet for the page has no distinguishable nodes.
    let (body, postamble) = sheet.split_once("Postamble:").unwrap();
    let content = &body[body.find("{1\n").unwrap()..];
    let duplicate = format!("{body}{content}Postamble:{postamble}");
    let parsed =
        parse_synctex_document_with_options(duplicate.as_bytes(), true, Some(1), None).unwrap();
    assert_eq!(parsed.sheet_list.len(), 2);
    let error = direct_occurrences_in_doc(&parsed, for_ranked((2, 3), 1)).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(
        !inverse_candidates_in_doc(&parsed, for_ranked((2, 3), 1))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn the_public_query_reads_the_pdf_companion_snapshot() {
    let fixture = Fixture::new();
    let rows = [ORDINARY, Row { tag: 2, ..ORDINARY }, ROWS[5]];
    let sidecar = fixture.sidecar(&rows);
    let dir = tempfile::tempdir().unwrap();
    let pdf = dir.path().join("doc.pdf");
    fs::write(&pdf, "pdf-v1").unwrap();
    let op = Operation::default();
    let point = for_ranked((2, 3), 1);
    let missing = resolve_inverse_direct(&pdf, point, &op).unwrap_err();
    assert_eq!(missing.kind(), io::ErrorKind::NotFound);
    fs::write(dir.path().join("doc.synctex"), &sidecar).unwrap();

    let parsed = fixture.parse(&rows);
    let markers = fixture.markers(&parsed, &rows);
    let found = resolve_inverse_direct(&pdf, point, &op).unwrap();
    let expected = [0, 1].map(|row| fixture.declared(rows[row], markers[row]));
    assert_eq!(found, expected);
    assert_eq!(found, direct_occurrences_in_doc(&parsed, point).unwrap());
    let absent = resolve_inverse_direct(&pdf, for_ranked((2, 3), 2), &op).unwrap();
    assert!(absent.is_empty());

    let invalid = InversePoint { page: 0, ..point };
    let error = resolve_inverse_direct(&pdf, invalid, &op).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    op.cancel();
    let cancelled = resolve_inverse_direct(&pdf, point, &op).unwrap_err();
    assert_eq!(cancelled.kind(), io::ErrorKind::Interrupted);
}

#[test]
fn sibling_references_keep_slots_across_nested_and_late_form_expansion() {
    let bytes = b"{1\n[1,1:0,0:400,792,0\nf7:5,10\nf9:12,88\nx1,2:7,=\nf8:6,20\nf7:8,30\n]\n}1\n\
        <8\n(1,3:0,2:10,2,0\nx1,3:1,1\n)\n>\n\
        <7\n[1,4:0,0:10,10,0\nf8:4,2\n]\n>\n<7\n<9\n>\n>\n";
    for page in [None, Some(1)] {
        let parsed = parse_synctex_document_with_options(&bytes[..], true, page, None).unwrap();
        let nodes = &parsed.nodes;
        let root = parsed.sheet_list[0].root;
        let parent = nodes[root].children[0];
        let siblings = &nodes[parent].children;
        let observed: Vec<_> = siblings
            .iter()
            .map(|&i| {
                assert_eq!(nodes[i].parent, Some(parent));
                (nodes[i].kind, nodes[i].h)
            })
            .collect();
        assert_eq!(observed, [(b'[', 5), (b'x', 7), (b'(', 6), (b'[', 8)]);
        assert_eq!(nodes[siblings[1]].v, 88);
        for &proxy in &[siblings[0], siblings[3]] {
            let child = &nodes[nodes[proxy].children[0]];
            assert_eq!(child.parent, Some(proxy));
            assert_eq!(child.kind, b'(');
            assert_eq!(child.h, nodes[proxy].h + 4);
        }
    }
}
