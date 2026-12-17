// proofs/verify-direct-sheet.py passes these bodies and their annotations to Verus.

/// A raw SyncTeX position in scaled points.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Point {
    pub h: i64,
    pub v: i64,
}

/// A supplied marker with its caller's evidence, its owner box and its own position.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DirectRecord<A> {
    pub anchor: A,
    pub extent: [i64; 4], // left, right, top, bottom in scaled points
    pub marker: Point,
}

/*verus
spec fn supports<A>(record: DirectRecord<A>, point: Point) -> bool {
    &&& record.marker.h == point.h
    &&& record.marker.v == point.v
    &&& record.extent@[0] <= point.h <= record.extent@[1]
    &&& record.extent@[2] <= point.v <= record.extent@[3]
}

// The supported indices below `end`, in increasing order.
spec fn direct_indices<A>(records: Seq<DirectRecord<A>>, point: Point, end: int) -> Seq<usize>
    decreases end,
{
    if end <= 0 {
        Seq::empty()
    } else {
        let before = direct_indices(records, point, end - 1);
        if supports(records[end - 1], point) { before.push((end - 1) as usize) } else { before }
    }
}

spec fn records_through<A>(records: Seq<DirectRecord<A>>, hits: Seq<usize>, point: Point, end: int) -> bool {
    &&& forall|j: int| 0 <= j < hits.len() ==> #[trigger] hits[j] < end
    &&& forall|i: int| 0 <= i < end ==> #[trigger] hits.contains(i as usize) == supports(records[i], point)
}

proof fn pushed_member<T>(seq: Seq<T>, value: T, item: T)
    ensures seq.push(value).contains(item) == (seq.contains(item) || value == item),
{
    let pushed = seq.push(value);
    if pushed.contains(item) {
        let i = choose|i: int| 0 <= i < pushed.len() && #[trigger] pushed[i] == item;
        if i < seq.len() {
            assert(seq[i] == item);
        }
    }
    if seq.contains(item) {
        let i = choose|i: int| 0 <= i < seq.len() && #[trigger] seq[i] == item;
        assert(pushed[i] == item);
    }
    if item == value { assert(pushed[seq.len() as int] == item); }
}

spec fn strictly_increasing(hits: Seq<usize>) -> bool {
    forall|j: int, k: int| 0 <= j < k < hits.len() ==> #[trigger] hits[j] < #[trigger] hits[k]
}
*/

pub(crate) fn supports_point<A>(record: &DirectRecord<A>, point: Point) -> bool /*verus-result hit*/
    /*verus ensures hit == supports(*record, point), */
{
    let [left, right, top, bottom] = record.extent;
    record.marker.h == point.h
        && record.marker.v == point.v
        && left <= point.h
        && point.h <= right
        && top <= point.v
        && point.v <= bottom
}

/// Each returned index identifies one original occurrence, even for duplicate anchors.
#[cfg(test)]
pub(crate) fn collect_direct<A>(records: &[DirectRecord<A>], point: Point) -> Vec<usize> /*verus-result hits*/
    /*verus
    ensures
        records_through(records@, hits@, point, records@.len() as int), strictly_increasing(hits@),
        hits@ == direct_indices(records@, point, records@.len() as int),
    */
{
    let mut hits = Vec::new();
    let mut index = 0;
    while index < records.len()
    /*verus
    invariant
        index <= records.len(),
        records_through(records@, hits@, point, index as int),
        strictly_increasing(hits@),
        hits@ == direct_indices(records@, point, index as int),
    decreases records.len() - index,
    */
    {
        /*verus let ghost old = hits@; */
        let hit = supports_point(&records[index], point);
        if hit {
            hits.push(index);
        }
        /*verus proof {
            let new = hits@;
            assert(new =~= if hit { old.push(index) } else { old });
            assert(new == direct_indices(records@, point, index + 1));
            assert(!old.contains(index));
            if hit { pushed_member(old, index, index); }
            assert(new.contains(index) == hit);
            assert forall|j: int| 0 <= j < new.len() implies #[trigger] new[j] < index + 1 by {
                if j < old.len() { assert(new[j] == old[j]); }
            }
            assert forall|i: int| 0 <= i < index + 1 implies
                #[trigger] new.contains(i as usize) == supports(records@[i], point) by {
                if i < index && hit { pushed_member(old, index, i as usize); }
            }
            assert forall|j: int, k: int| 0 <= j < k < new.len() implies
                #[trigger] new[j] < #[trigger] new[k] by {
                if k < old.len() {
                    assert(new[j] == old[j] && new[k] == old[k]);
                } else {
                    assert(new[j] == old[j]);
                }
            }
        } */
        index += 1;
    }
    hits
}

/// The anchors of [`collect_direct`]'s occurrences, in its order: every supported record's
/// anchor once, and nothing else.
#[cfg(test)]
pub(crate) fn direct_anchors<A: Copy>(records: &[DirectRecord<A>], point: Point) -> Vec<A> /*verus-result anchors*/
    /*verus
    ensures
        anchors@ == direct_indices(records@, point, records@.len() as int)
            .map_values(|index: usize| records@[index as int].anchor),
    */
{
    let hits = collect_direct(records, point);
    let mut anchors = Vec::new();
    let mut at = 0;
    while at < hits.len()
    /*verus
    invariant
        at <= hits.len(),
        records_through(records@, hits@, point, records@.len() as int),
        anchors@.len() == at,
        forall|k: int| 0 <= k < at ==> #[trigger] anchors@[k] == records@[hits@[k] as int].anchor,
    decreases hits.len() - at,
    */
    {
        anchors.push(records[hits[at]].anchor);
        at += 1;
    }
    /*verus proof {
        assert(anchors@ =~= hits@.map_values(|index: usize| records@[index as int].anchor));
    } */
    anchors
}

/*verus
// Projecting the occurrences through any key, such as an independently supplied canonical
// file identity, is exact as a set of keys. Two occurrences can share one key.
proof fn projected_key_membership<A, K>(
    records: Seq<DirectRecord<A>>, hits: Seq<usize>, point: Point, key: spec_fn(A) -> K, value: K,
)
    requires records.len() <= usize::MAX, records_through(records, hits, point, records.len() as int),
    ensures
        (exists|j: int| 0 <= j < hits.len() && #[trigger] key(records[hits[j] as int].anchor) == value)
        == (exists|i: int| 0 <= i < records.len() && #[trigger] supports(records[i], point)
            && key(records[i].anchor) == value),
{
    if exists|j: int| 0 <= j < hits.len() && #[trigger] key(records[hits[j] as int].anchor) == value {
        let j = choose|j: int| 0 <= j < hits.len() && #[trigger] key(records[hits[j] as int].anchor) == value;
        let i = hits[j] as int;
        assert(hits.contains(i as usize));
        assert(supports(records[i], point));
    }
    if exists|i: int| 0 <= i < records.len() && #[trigger] supports(records[i], point)
        && key(records[i].anchor) == value {
        let i = choose|i: int| 0 <= i < records.len() && #[trigger] supports(records[i], point)
            && key(records[i].anchor) == value;
        assert(hits.contains(i as usize));
        let j = choose|j: int| 0 <= j < hits.len() && #[trigger] hits[j] == i as usize;
        assert(hits[j] as int == i);
        assert(key(records[hits[j] as int].anchor) == value);
    }
}
*/
