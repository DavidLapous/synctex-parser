#[verus::trusted]
uninterp spec fn float_gt(a: f32, b: f32) -> bool;

#[verus::trusted]
uninterp spec fn float_finite(value: f32) -> bool;

spec fn inverse_point_valid(point: InversePoint) -> bool {
    point.page > 0 && float_finite(point.x) && float_finite(point.y_from_top) &&
        float_finite(point.page_height_pt) && float_gt(point.page_height_pt, 0.0f32)
}

#[verus::trusted]
uninterp spec fn path_key(file: Seq<char>) -> Seq<Seq<char>>;

spec fn same_position(a: SourceLocation, b: SourceLocation) -> bool {
    path_key(a.file@) == path_key(b.file@) && a.line == b.line && a.byte_column == b.byte_column
}

spec fn forward_rank(candidate: ForwardCandidate) -> nat {
    let w = float_gt(candidate.rect.right, candidate.rect.left);
    let h = float_gt(candidate.rect.bottom, candidate.rect.top);
    if w && h { 2 } else if w || h { 1 } else { 0 }
}

spec fn ranks_first(candidates: Seq<ForwardCandidate>, i: int) -> bool {
    &&& 0 <= i < candidates.len()
    &&& forward_rank(candidates[i]) > 0
    &&& forall|j: int| 0 <= j < i ==>
        #[trigger] forward_rank(candidates[j]) < forward_rank(candidates[i])
    &&& forall|j: int| i < j < candidates.len() ==>
        #[trigger] forward_rank(candidates[j]) <= forward_rank(candidates[i])
}

spec fn first_inverse_reference(resolutions: Seq<QualifiedInverse>, i: int) -> bool {
    &&& 0 <= i < resolutions.len()
    &&& if resolutions[i].0.location.precise {
        forall|j: int| 0 <= j < i ==> !(#[trigger] resolutions[j]).0.location.precise
    } else {
        i == 0 && forall|j: int| 0 <= j < resolutions.len() ==>
            !(#[trigger] resolutions[j]).0.location.precise
    }
}

spec fn different(resolutions: Seq<QualifiedInverse>, i: int, reference: int) -> bool {
    !same_position(resolutions[i].0.location, resolutions[reference].0.location)
}

spec fn expected_ambiguity(resolutions: Seq<QualifiedInverse>, reference: int) -> Option<InverseAmbiguity> {
    if resolutions[reference].0.location.precise {
        if exists|i: int| 0 <= i < resolutions.len() &&
            resolutions[i].0.location.precise && #[trigger] different(resolutions, i, reference) {
            Some(InverseAmbiguity::PrecisePositions)
        } else if exists|i: int| 0 <= i < resolutions.len() &&
            resolutions[i].2 && #[trigger] different(resolutions, i, reference) {
            Some(InverseAmbiguity::OpposingWordTie)
        } else {
            None
        }
    } else if exists|i: int| 0 <= i < resolutions.len() &&
        #[trigger] different(resolutions, i, reference) {
        Some(InverseAmbiguity::CoarseAnchors)
    } else {
        None
    }
}

spec fn expected_selection(
    resolutions: Seq<QualifiedInverse>,
    reference: int,
    best_guess: bool,
    out: Result<(usize, Option<InverseAmbiguity>), InverseAmbiguity>,
) -> bool {
    &&& first_inverse_reference(resolutions, reference)
    &&& match expected_ambiguity(resolutions, reference) {
        None => out == Ok((reference as usize, None)),
        Some(reason) => if best_guess { out == Ok((0usize, Some(reason))) } else { out == Err(reason) },
    }
}

// The reference byte is independently known to be inside the literal span.
// The rest of the accepted precise evidence must agree with that byte.
spec fn direct_span_evidence(
    candidates: Seq<QualifiedInverse>,
    witness: int,
    expected_file: Seq<char>,
    line: u32,
    start: usize,
    end: usize,
) -> bool {
    &&& 0 <= witness < candidates.len()
    &&& candidates[witness].0.location.precise
    &&& path_key(candidates[witness].0.location.file@) == path_key(expected_file)
    &&& candidates[witness].0.location.line == line
    &&& start <= candidates[witness].0.location.byte_column < end
    &&& forall|i: int| 0 <= i < candidates.len() &&
        (candidates[i].0.location.precise || candidates[i].2) ==>
            !#[trigger] different(candidates, i, witness)
}

fn strict_preserves_source_span(
    candidates: &[QualifiedInverse],
    expected_file: &str,
    line: u32,
    start: usize,
    end: usize,
    Ghost(witness): Ghost<int>,
) -> (out: Result<(usize, Option<InverseAmbiguity>), InverseAmbiguity>)
    requires direct_span_evidence(candidates@, witness, expected_file@, line, start, end),
    ensures
        out matches Ok((i, None)) &&
        i < candidates.len() &&
        candidates@[i as int].0.location.precise &&
        path_key(candidates@[i as int].0.location.file@) == path_key(expected_file@) &&
        candidates@[i as int].0.location.line == line &&
        start <= candidates@[i as int].0.location.byte_column < end,
{
    let out = select_inverse_target(candidates, false);
    proof {
        let seq = candidates@;
        let first = choose|i: int| #[trigger] expected_selection(seq, i, false, out);
        assert(first_inverse_reference(seq, first));
        assert(seq[witness].0.location.precise);
        assert(seq[first].0.location.precise);
        assert(!different(seq, first, witness));
        assert forall|j: int| 0 <= j < seq.len() &&
            (seq[j].0.location.precise || seq[j].2) implies
            !#[trigger] different(seq, j, first) by {
            assert(!different(seq, j, witness));
        }
        assert(expected_ambiguity(seq, first).is_none());
        assert(out == Ok((first as usize, None)));
    }
    out
}

struct WitnessedHit<'a> {
    point: InversePoint,
    candidates: &'a [QualifiedInverse],
    witness: usize,
}

// The snapshot fixes the semantics of this function; the caller supplies the
// qualified batch at each point. No law about an actual parser is assumed.
spec fn witnessed_forward_hit(
    candidate: ForwardCandidate,
    hit: WitnessedHit,
    qualified_at: spec_fn(InversePoint) -> Seq<QualifiedInverse>,
    prints_span_at: spec_fn(InversePoint, Seq<char>, u32, usize, usize) -> bool,
    expected_file: Seq<char>,
    line: u32,
    start: usize,
    end: usize,
) -> bool {
    &&& inverse_point_valid(hit.point)
    &&& hit.point.page == candidate.page
    &&& float_gt(hit.point.x, candidate.rect.left)
    &&& float_gt(candidate.rect.right, hit.point.x)
    &&& float_gt(hit.point.y_from_top, candidate.rect.top)
    &&& float_gt(candidate.rect.bottom, hit.point.y_from_top)
    &&& prints_span_at(hit.point, expected_file, line, start, end)
    &&& hit.candidates@ == qualified_at(hit.point)
    &&& direct_span_evidence(hit.candidates@, hit.witness as int, expected_file, line, start, end)
}

// Compose the real baseline anchor and strict selector. There is no user
// callback in this harness. Batches, points, and reference ownership are
// evidence about a fixed snapshot, rather than asserted properties of TeX.
fn witnessed_source_span_round_trip<'a>(
    candidates: &[ForwardCandidate],
    hits: &'a [WitnessedHit<'a>],
    expected_file: &str,
    line: u32,
    start: usize,
    end: usize,
    Ghost(qualified_at): Ghost<spec_fn(InversePoint) -> Seq<QualifiedInverse>>,
    Ghost(prints_span_at): Ghost<spec_fn(InversePoint, Seq<char>, u32, usize, usize) -> bool>,
) -> (out: (Option<usize>, Option<Result<(usize, Option<InverseAmbiguity>), InverseAmbiguity>>))
    requires
        hits.len() == candidates.len(),
        exists|i: int| 0 <= i < candidates@.len() && #[trigger] forward_rank(candidates@[i]) == 2,
        forall|i: int| 0 <= i < candidates@.len() && #[trigger] forward_rank(candidates@[i]) == 2 ==>
            witnessed_forward_hit(candidates@[i], hits@[i], qualified_at, prints_span_at, expected_file@, line, start, end),
    ensures
        match out {
            (Some(i), Some(Ok((j, None)))) => {
                &&& i < candidates.len()
                &&& ranks_first(candidates@, i as int)
                &&& witnessed_forward_hit(candidates@[i as int], hits@[i as int], qualified_at, prints_span_at,
                    expected_file@, line, start, end)
                &&& j < hits@[i as int].candidates@.len()
                &&& hits@[i as int].candidates@[j as int].0.location.precise
                &&& path_key(hits@[i as int].candidates@[j as int].0.location.file@) == path_key(expected_file@)
                &&& hits@[i as int].candidates@[j as int].0.location.line == line
                &&& start <= hits@[i as int].candidates@[j as int].0.location.byte_column < end
            },
            _ => false,
        },
{
    let chosen = forward_anchor(candidates);
    if let Some(i) = chosen {
        proof {
            let area = choose|j: int| 0 <= j < candidates@.len() && #[trigger] forward_rank(candidates@[j]) == 2;
            assert(forward_rank(candidates@[i as int]) == 2) by {
                if area < i {
                    assert(forward_rank(candidates@[area]) < forward_rank(candidates@[i as int]));
                } else if area > i {
                    assert(forward_rank(candidates@[area]) <= forward_rank(candidates@[i as int]));
                }
            }
            assert(witnessed_forward_hit(candidates@[i as int], hits@[i as int], qualified_at, prints_span_at,
                expected_file@, line, start, end));
        }
        let hit = &hits[i];
        let selected = strict_preserves_source_span(
            hit.candidates, expected_file, line, start, end, Ghost(hit.witness as int),
        );
        (chosen, Some(selected))
    } else {
        proof {
            let area = choose|j: int| 0 <= j < candidates@.len() && #[trigger] forward_rank(candidates@[j]) == 2;
            assert(forward_rank(candidates@[area]) == 0);
        }
        (None, None)
    }
}

// Compose the actual anchor selection with the callback index admission. The
// index is arbitrary, so the result is the delivered member at that index, or
// else the first-ranked anchor. It is never geometry outside the slice.
fn delivered_forward_selection(
    candidates: &[ForwardCandidate],
    proposed: usize,
) -> (out: Option<&ForwardCandidate>)
    ensures
        match out {
            Some(selected) => {
                &&& exists|i: int| 0 <= i < candidates@.len() && #[trigger] candidates@[i] == *selected
                &&& proposed < candidates.len() ==> *selected == candidates@[proposed as int]
                &&& proposed >= candidates.len() ==> exists|i: int|
                    #[trigger] ranks_first(candidates@, i) && *selected == candidates@[i]
            },
            None => forall|i: int| 0 <= i < candidates@.len() ==>
                #[trigger] forward_rank(candidates@[i]) == 0,
        },
{
    match forward_anchor(candidates) {
        Some(anchor) => {
            let selected = delivered_forward_candidate(candidates, proposed, anchor);
            proof {
                let member = if proposed < candidates.len() { proposed as int } else { anchor as int };
                assert(0 <= member < candidates@.len() && candidates@[member] == *selected);
                assert(ranks_first(candidates@, anchor as int));
            }
            Some(selected)
        },
        None => None,
    }
}
