use crate::{ForwardCandidate, InversePoint, InverseResolution, SourceLocation};
use std::path::Path;

// These bodies are also checked by the source-position proof runner.

pub(crate) type QualifiedInverse = (InverseResolution, Option<SourceLocation>, bool);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum InverseAmbiguity {
    PrecisePositions,
    OpposingWordTie,
    CoarseAnchors,
}

impl InverseAmbiguity {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::PrecisePositions => "ambiguous inverse search: multiple precise source locations",
            Self::OpposingWordTie => {
                "ambiguous inverse search: tied words oppose a precise location"
            }
            Self::CoarseAnchors => "ambiguous inverse search: multiple coarse source anchors",
        }
    }
}

/*verus
#[verus::trusted]
#[verifier::external_body]
*/
fn greater(a: f32, b: f32) -> bool /*verus-result out*/
    /*verus
    ensures out == float_gt(a, b),
    */
{
    a > b
}

/*verus
#[verus::trusted]
#[verifier::external_body]
*/
fn finite(value: f32) -> bool /*verus-result out*/
    /*verus
    ensures out == float_finite(value),
    */
{
    value.is_finite()
}

pub(crate) fn valid_inverse_point(point: InversePoint) -> bool /*verus-result out*/
    /*verus
    ensures out == inverse_point_valid(point),
    */
{
    point.page > 0
        && finite(point.x)
        && finite(point.y_from_top)
        && finite(point.page_height_pt)
        && greater(point.page_height_pt, 0.0)
}

/*verus
#[verus::trusted]
#[verifier::external_body]
*/
fn same_path(a: &str, b: &str) -> bool /*verus-result out*/
    /*verus
    ensures out == (path_key(a@) == path_key(b@)),
    */
{
    Path::new(a) == Path::new(b)
}

pub(crate) fn same_source_position(a: &SourceLocation, b: &SourceLocation) -> bool /*verus-result out*/
    /*verus
    ensures out == same_position(*a, *b),
    */
{
    same_path(&a.file, &b.file) && a.line == b.line && a.byte_column == b.byte_column
}

/// Prefer the first area, then the first candidate with either positive extent.
pub(crate) fn forward_anchor(candidates: &[ForwardCandidate]) -> Option<usize> /*verus-result out*/
    /*verus
    ensures
        match out {
            Some(i) => ranks_first(candidates@, i as int),
            None => (forall|i: int| 0 <= i < candidates@.len() ==>
                #[trigger] forward_rank(candidates@[i]) == 0),
        },
    */
{
    let mut fallback = None;
    let mut i = 0;
    while i < candidates.len()
    /*verus
    invariant
        i <= candidates@.len(),
        forall|j: int| 0 <= j < i ==> #[trigger] forward_rank(candidates@[j]) < 2,
        match fallback {
            Some(j) => {
                &&& j < i && forward_rank(candidates@[j as int]) == 1
                &&& forall|k:int| 0 <= k < j ==> #[trigger] forward_rank(candidates@[k]) == 0
            },
            None => (forall|j: int| 0 <= j < i ==>
                #[trigger] forward_rank(candidates@[j]) == 0),
        },
    decreases candidates.len() - i,
    */
    {
        let rect = &candidates[i].rect;
        let width = greater(rect.right, rect.left);
        let height = greater(rect.bottom, rect.top);
        if width && height {
            return Some(i);
        }
        if fallback.is_none() && (width || height) {
            fallback = Some(i);
        }
        i += 1;
    }
    fallback
}

/// Take the delivered candidate at the proposed index, else the compiler anchor.
pub(crate) fn delivered_forward_candidate(
    candidates: &[ForwardCandidate],
    proposed: usize,
    anchor: usize,
) -> &ForwardCandidate /*verus-result out*/
    /*verus
    requires anchor < candidates.len(),
    ensures *out == if proposed < candidates.len() {
        candidates@[proposed as int]
    } else {
        candidates@[anchor as int]
    },
    */
{
    match candidates.get(proposed) {
        Some(candidate) => candidate,
        None => &candidates[anchor],
    }
}

fn classify_inverse(resolutions: &[QualifiedInverse]) -> Result<usize, InverseAmbiguity> /*verus-result out*/
    /*verus
    requires resolutions.len() > 0,
    ensures exists|i: int| first_inverse_reference(resolutions@, i) &&
        match #[trigger] expected_ambiguity(resolutions@, i) {
            None => out == Ok(i as usize),
            Some(reason) => out == Err(reason),
        },
    */
{
    let mut reference = 0;
    while reference < resolutions.len() && !resolutions[reference].0.location.precise
    /*verus
    invariant
        reference <= resolutions@.len(),
        forall|j: int| 0 <= j < reference ==> !(#[trigger] resolutions@[j]).0.location.precise,
    decreases resolutions.len() - reference,
    */
    {
        reference += 1;
    }
    if reference < resolutions.len() {
        /*verus proof { assert(first_inverse_reference(resolutions@, reference as int)); } */
        let anchor = &resolutions[reference].0.location;
        let mut tied = false;
        let mut i = 0;
        while i < resolutions.len()
        /*verus
        invariant
            i <= resolutions@.len(),
            0 <= reference < resolutions@.len(),
            first_inverse_reference(resolutions@, reference as int),
            anchor == &resolutions@[reference as int].0.location,
            anchor.precise,
            forall|j: int| 0 <= j < i && resolutions@[j].0.location.precise ==>
                !#[trigger] different(resolutions@, j, reference as int),
            tied == (exists|j: int| 0 <= j < i && resolutions@[j].2 &&
                #[trigger] different(resolutions@, j, reference as int)),
        decreases resolutions.len() - i,
        */
        {
            /*verus let ghost previous_tie = tied; */
            let (entry, _, word_tied) = &resolutions[i];
            if (entry.location.precise || *word_tied)
                && !same_source_position(anchor, &entry.location)
            {
                if entry.location.precise {
                    /*verus
                    proof {
                        assert(different(resolutions@, i as int, reference as int));
                        assert(expected_ambiguity(resolutions@, reference as int)
                            == Some(InverseAmbiguity::PrecisePositions));
                    }
                    */
                    return Err(InverseAmbiguity::PrecisePositions);
                }
                tied = true;
            }
            /*verus
            proof {
                let r = reference as int;
                assert(tied == (previous_tie || (resolutions@[i as int].2 &&
                    different(resolutions@, i as int, r))));
                if tied {
                    if !previous_tie {
                        assert(resolutions@[i as int].2 && different(resolutions@, i as int, r));
                        assert(exists|j: int| 0 <= j < i + 1 && resolutions@[j].2 &&
                            #[trigger] different(resolutions@, j, r));
                    }
                } else if exists|j: int| 0 <= j < i + 1 && resolutions@[j].2 &&
                    #[trigger] different(resolutions@, j, r) {
                    let witness = choose|j: int| 0 <= j < i + 1 && resolutions@[j].2 &&
                        #[trigger] different(resolutions@, j, r);
                    if witness < i {
                        assert(previous_tie);
                    } else {
                        assert(witness == i);
                    }
                    assert(false);
                }
            }
            */
            i += 1;
        }
        /*verus proof { assert(first_inverse_reference(resolutions@, reference as int)); } */
        if tied {
            /*verus
            proof {
                assert(expected_ambiguity(resolutions@, reference as int)
                    == Some(InverseAmbiguity::OpposingWordTie));
            }
            */
            Err(InverseAmbiguity::OpposingWordTie)
        } else {
            /*verus proof { assert(expected_ambiguity(resolutions@, reference as int).is_none()); } */
            Ok(reference)
        }
    } else {
        /*verus proof { assert(first_inverse_reference(resolutions@, 0)); } */
        let anchor = &resolutions[0].0.location;
        let mut i = 1;
        while i < resolutions.len()
        /*verus
        invariant
            1 <= i <= resolutions@.len(),
            first_inverse_reference(resolutions@, 0),
            anchor == &resolutions@[0].0.location,
            !anchor.precise,
            forall|j: int| 0 <= j < i ==> !#[trigger] different(resolutions@, j, 0),
        decreases resolutions.len() - i,
        */
        {
            if !same_source_position(anchor, &resolutions[i].0.location) {
                /*verus
                proof {
                    assert(different(resolutions@, i as int, 0));
                    assert(expected_ambiguity(resolutions@, 0) == Some(InverseAmbiguity::CoarseAnchors));
                }
                */
                return Err(InverseAmbiguity::CoarseAnchors);
            }
            i += 1;
        }
        /*verus proof { assert(expected_ambiguity(resolutions@, 0).is_none()); } */
        Ok(0)
    }
}

/// Select from the successful qualifications without changing their order.
pub(crate) fn select_inverse_target(
    resolutions: &[QualifiedInverse],
    best_guess: bool,
) -> Result<(usize, Option<InverseAmbiguity>), InverseAmbiguity> /*verus-result out*/
    /*verus
    requires resolutions.len() > 0,
    ensures
        exists|i: int| #[trigger] expected_selection(resolutions@, i, best_guess, out),
        match out { Ok((i, _)) => i < resolutions.len(), Err(_) => !best_guess },
    */
{
    let classification = classify_inverse(resolutions);
    let out = match classification {
        Ok(index) => Ok((index, None)),
        Err(reason) if best_guess => Ok((0, Some(reason))),
        Err(reason) => Err(reason),
    };
    /*verus
    proof {
        let reference = choose|i: int| first_inverse_reference(resolutions@, i) &&
            match #[trigger] expected_ambiguity(resolutions@, i) {
                None => classification == Ok(i as usize),
                Some(reason) => classification == Err(reason),
            };
        assert(expected_selection(resolutions@, reference, best_guess, out));
    }
    */
    out
}

/// The compiler anchor must support the proposed line and the original filename spelling.
pub(crate) fn accepts_inverse_refinement(
    target: &SourceLocation,
    anchor: Option<&SourceLocation>,
    line: u32,
    compiler_line: u32,
    graphics: bool,
) -> bool /*verus-result out*/
    /*verus
    ensures out == match anchor {
        None => false,
        Some(a) => target.file@ == a.file@ &&
            (line == a.line || compiler_line == a.line || graphics),
    },
    */
{
    match anchor {
        None => false,
        Some(anchor) => {
            target.file == anchor.file
                && (line == anchor.line || compiler_line == anchor.line || graphics)
        }
    }
}

/// Store the coordinates of the accepted prefix without changing its file.
pub(crate) fn set_inverse_position(
    target: &mut SourceLocation,
    line: u32,
    byte: usize,
    column: usize,
    scalar_column: usize,
)
/*verus
ensures
    final(target).file == old(target).file,
    final(target).line == line,
    final(target).byte_column == byte,
    final(target).column == column,
    final(target).column_char == scalar_column,
    final(target).precise,
*/
{
    target.line = line;
    target.byte_column = byte;
    target.column = column;
    target.column_char = scalar_column;
    target.precise = true;
}
