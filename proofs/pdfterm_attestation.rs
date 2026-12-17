verus! {
// The source-to-PDF callback chooses a delivered index. If out of range, the actual
// forward selector uses the first ranked compiler anchor instead.
spec fn admitted_index(candidates: Seq<ForwardCandidate>, proposed: usize, chosen: int) -> bool {
    &&& 0 <= chosen < candidates.len()
    &&& if proposed < candidates.len() { chosen == proposed } else { ranks_first(candidates, chosen) }
}

proof fn first_rank_is_unique(candidates: Seq<ForwardCandidate>, a: int, b: int)
    requires ranks_first(candidates, a), ranks_first(candidates, b),
    ensures a == b,
{
    if a < b {
        assert(forward_rank(candidates[b]) <= forward_rank(candidates[a]));
        assert(forward_rank(candidates[a]) < forward_rank(candidates[b]));
    } else if b < a {
        assert(forward_rank(candidates[a]) <= forward_rank(candidates[b]));
        assert(forward_rank(candidates[b]) < forward_rank(candidates[a]));
    }
}

spec fn representative_point(coordinates: SourcePageCoordinates, page: u32, reply: ClickReply) -> InversePoint
    recommends reply.1.is_some(), page < u32::MAX,
{
    let (x, y) = reply.1.unwrap();
    InversePoint { page: (page + 1) as u32, x, y_from_top: float_sub(coordinates.height, y), page_height_pt: coordinates.height }
}

spec fn strictly_inside(point: InversePoint, candidate: ForwardCandidate) -> bool {
    point.page == candidate.page
        && float_gt(point.x, candidate.rect.left) && float_gt(candidate.rect.right, point.x)
        && float_gt(point.y_from_top, candidate.rect.top) && float_gt(candidate.rect.bottom, point.y_from_top)
}

// `candidate_attests` pairs delivered geometry with the occurrence by independent evidence.
// `source_for` pairs that occurrence with the literal source byte. Neither attestation
// follows from an Input spelling, compiler column or geometry alone.
// `qualified_at` denotes the supplied strict batch at the actual representative, not a claim
// that PDFium or the parser will always produce such a batch.
fn delivered_attested_return<'a, A: Copy>(
    candidates: &'a [ForwardCandidate], proposed: usize,
    coordinates: SourcePageCoordinates, transform: &SidecarTransform, page: u32,
    x: u32, y: u32, reply: ClickReply, records: &[DirectRecord<A>],
    qualifiers: &[QualifiedInverse], file: &str, line: u32, byte: usize,
    Ghost(chosen): Ghost<int>, Ghost(raw): Ghost<Point>, Ghost(witness): Ghost<int>, Ghost(qw): Ghost<int>,
    Ghost(candidate_attests): Ghost<spec_fn(ForwardCandidate, A) -> bool>,
    Ghost(source_for): Ghost<spec_fn(A) -> (Seq<Seq<char>>, u32, usize)>,
    Ghost(qualified_at): Ghost<spec_fn(InversePoint) -> Seq<QualifiedInverse>>,
) -> (out: (&'a ForwardCandidate, Result<Vec<A>, ()>, Result<(usize, Option<InverseAmbiguity>), InverseAmbiguity>))
    requires
        exists|j: int| 0 <= j < candidates.len() && #[trigger] forward_rank(candidates@[j]) > 0,
        admitted_index(candidates@, proposed, chosen),
        page <= i32::MAX as u32, reply.0 == (x as i32, y as i32),
        observed_in_cell(coordinates, transform, reply, raw),
        strictly_inside(representative_point(coordinates, page, reply), candidates@[chosen]),
        0 <= witness < records.len(), supports(records@[witness], raw),
        candidates@[chosen].source_line == line,
        candidate_attests(candidates@[chosen], records@[witness].anchor),
        source_for(records@[witness].anchor) == (path_key(file@), line, byte),
        qualifiers@ == qualified_at(representative_point(coordinates, page, reply)),
        byte < usize::MAX,
        direct_span_evidence(qualifiers@, qw, file@, line, byte, (byte + 1) as usize),
    ensures
        *out.0 == candidates@[chosen],
        out.0.source_line == line,
        candidate_attests(*out.0, records@[witness].anchor),
        out.1.is_ok() && out.1.unwrap()@.contains(records@[witness].anchor),
        (forall|j:int| 0 <= j < records.len() ==> (#[trigger] supports(records@[j], raw) == (j == witness))) ==>
            out.1.unwrap()@ == seq![records@[witness].anchor],
        out.2 matches Ok((i, None)) && i < qualifiers.len()
            && qualifiers@[i as int].0.location.precise
            && path_key(qualifiers@[i as int].0.location.file@) == path_key(file@)
            && qualifiers@[i as int].0.location.line == line
            && qualifiers@[i as int].0.location.byte_column == byte,
{
    let ranked = forward_anchor(candidates);
    proof { assert(ranked.is_some()); }
    let anchor = ranked.unwrap();
    let selected = delivered_forward_candidate(candidates, proposed, anchor);
    proof {
        if proposed >= candidates.len() { first_rank_is_unique(candidates@, anchor as int, chosen); }
        assert(*selected == candidates@[chosen]);
        assert(strictly_inside(representative_point(coordinates, page, reply), *selected));
    }
    let direct = recover_attested_occurrence(
        coordinates, transform, page, x, y, reply, records,
        Ghost(raw), Ghost(witness), Ghost(records@[witness].anchor),
    );
    let inverse = strict_preserves_source_span(qualifiers, file, line, byte, byte + 1, Ghost(qw));
    (selected, direct, inverse)
}

fn strict_rejects_distinct_precise(qualifiers: &[QualifiedInverse], Ghost(a): Ghost<int>, Ghost(b): Ghost<int>)
    -> (out: Result<(usize, Option<InverseAmbiguity>), InverseAmbiguity>)
    requires
        0 <= a < qualifiers.len(), 0 <= b < qualifiers.len(),
        qualifiers@[a].0.location.precise, qualifiers@[b].0.location.precise,
        different(qualifiers@, a, b),
    ensures out == Err(InverseAmbiguity::PrecisePositions),
{
    let out = select_inverse_target(qualifiers, false);
    proof {
        let q = qualifiers@;
        let j = choose|j: int| #[trigger] expected_selection(q, j, false, out);
        assert(first_inverse_reference(q, j));
        assert(q[j].0.location.precise);
        if !different(q, a, j) { assert(different(q, b, j)); }
        assert(expected_ambiguity(q, j) == Some(InverseAmbiguity::PrecisePositions));
    }
    out
}

// A completed glyph or raw lookup is input evidence here. The production
// Option chain tries the former only with a word and a glyph suggestion.
fn select_click_result(
    word: Option<()>, glyph_point: Option<()>, glyph_answer: Result<InverseResolution, ()>,
    raw_answer: Result<InverseResolution, ()>,
) -> (out: Result<InverseResolution, ()>)
    ensures out == if word.is_some() && glyph_point.is_some() && glyph_answer.is_ok()
        && glyph_answer.unwrap().location.precise { glyph_answer } else { raw_answer },
{
    /* GLYPH_BRANCH */
}

// For a bidirectionally unique attested relation, any two successful choices are inverse
// on its domain. This derives the identity from uniqueness, not from a pixel inverse axiom.
proof fn inverse_on_unique_attestations<S, A>(relation: spec_fn(S, A) -> bool,
    source: S, occurrence: A, recovered_source: S, recovered_occurrence: A)
    requires relation(source, occurrence), relation(recovered_source, occurrence),
        relation(source, recovered_occurrence),
        forall|other: S| #[trigger] relation(other, occurrence) ==> other == source,
        forall|other: A| #[trigger] relation(source, other) ==> other == occurrence,
    ensures recovered_source == source, recovered_occurrence == occurrence,
{}
}
