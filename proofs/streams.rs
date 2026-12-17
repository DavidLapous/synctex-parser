// Executable transitions extracted by verify-streams.py. Rows begin after UTF-8 and
// integer decoding, exactly as in the two consumers; allocations and I/O may fail.
use vstd::prelude::*;
use vstd::std_specs::hash::{hash_map_wf, hash_set_wf};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

verus! {
broadcast use vstd::std_specs::hash::group_hash_axioms;

/* ROW_TYPE */

#[verifier::inline]
spec fn action(first: Option<u8>, decoded: Option<u32>, d: int, seen: Set<u32>) -> FormRow {
    if d != 0 { FormRow::Skip }
    else if first == Some(b'<') {
        match decoded {
            Some(t) if !seen.contains(t) => FormRow::Define(t),
            _ => FormRow::Skip,
        }
    } else { FormRow::Other }
}

#[verifier::inline]
spec fn after(first: Option<u8>, d: int, a: FormRow) -> int {
    if first == Some(b'<') && a == FormRow::Skip { d + 1 }
    else if first == Some(b'>') && d > 0 { d - 1 }
    else { d }
}

fn parser_row(first: Option<u8>, decoded: Option<u32>, depth: &mut usize,
    forms: &HashMap<u32,usize>) -> (out: FormRow)
    requires *old(depth) < usize::MAX, hash_map_wf(forms),
    ensures out == action(first, decoded, *old(depth) as int, forms@.dom()),
        *final(depth) == after(first, *old(depth) as int, out),
{
    /* PARSER_ROW */
}

fn scanner_row(first: Option<u8>, decoded: Option<u32>, depth: &mut usize,
    registered: &HashMap<u32,usize>, defined: &HashSet<u32>) -> (out: FormRow)
    requires *old(depth) < usize::MAX, hash_map_wf(registered), hash_set_wf(defined),
    ensures out == action(first, decoded, *old(depth) as int, registered@.dom().union(defined@)),
        *final(depth) == after(first, *old(depth) as int, out),
{
    /* SCANNER_ROW */
}

// A streaming lookahead starts with registered = parser's prefix and defined empty;
// a whole-file lookup starts with registered empty. Same relation after each row.
fn agree_step(first: Option<u8>, decoded: Option<u32>, root: usize,
    forms: &mut HashMap<u32,usize>, registered: &HashMap<u32,usize>, defined: &mut HashSet<u32>,
    parser_depth: &mut usize, scan_depth: &mut usize)
    requires hash_map_wf(old(forms)), hash_map_wf(registered), hash_set_wf(old(defined)),
        old(forms)@.dom() == registered@.dom().union(old(defined)@),
        *old(parser_depth) == *old(scan_depth) < usize::MAX,
    ensures hash_map_wf(final(forms)), hash_set_wf(final(defined)),
        final(forms)@.dom() == registered@.dom().union(final(defined)@),
        old(forms)@.dom().subset_of(final(forms)@.dom()),
        *final(parser_depth) == *final(scan_depth),
        *final(parser_depth) <= *old(parser_depth) + 1,
{
    let a = parser_row(first, decoded, parser_depth, forms);
    let b = scanner_row(first, decoded, scan_depth, registered, defined);
    assert(a == b);
    if let FormRow::Define(tag) = a {
        /* ADD_FORM */
    }
    if let FormRow::Define(tag) = b {
        /* ADD_TAG */
    }
    assert(forms@.dom() =~= registered@.dom().union(defined@));
}

// A single lookahead can be reused later. The rows consumed since its
// construction may have added definitions, but never removed any.
proof fn reuse_lookahead(before:Set<u32>, now:Set<u32>, later:Set<u32>, all:Set<u32>)
    requires all == before.union(later), before.subset_of(now), now.subset_of(all),
    ensures all == now.union(later),
{
    assert(all =~= now.union(later));
}

fn admitted_reference(forms: &HashMap<u32,usize>, later: &HashSet<u32>, ftag: u32,
    final_forms: &HashMap<u32,usize>) -> (registered: bool)
    requires hash_map_wf(forms), hash_set_wf(later), hash_map_wf(final_forms),
        final_forms@.dom() == forms@.dom().union(later@),
    ensures registered == final_forms@.contains_key(ftag),
{
    /* ADMIT */
}

// A reference placeholder has a fresh arena ID; replacing an earlier reference
// with a fresh proxy cannot change the position of any other waiting reference.
spec fn at_slot(children: Seq<usize>, slot: int, id: usize) -> bool {
    &&& 0 <= slot < children.len()
    &&& children[slot] == id
    &&& forall|i: int| 0 <= i < slot ==> #[trigger] children[i] != id
}

fn remember(children: &mut Vec<usize>, ref_idx: usize, p_idx:usize, page:u32,
    sheet:Option<usize>, ftag:u32, fx:i64, fy:i64) -> (saved:(usize,usize))
    requires forall|i: int| 0 <= i < old(children)@.len() ==> #[trigger] old(children)@[i] < ref_idx,
    ensures saved.1 == p_idx, at_slot(final(children)@, saved.0 as int, ref_idx),
        final(children)@ == old(children)@.push(ref_idx),
        forall|slot: int, id: usize| at_slot(old(children)@, slot, id)
            ==> at_slot(final(children)@, slot, id),
{
    /* SAVE */
    /* ROUTE */
}

fn substitute(children: &mut Vec<usize>, slot: usize, id: usize, proxy: usize)
    requires at_slot(old(children)@, slot as int, id),
        forall|i: int| 0 <= i < old(children)@.len() ==> #[trigger] old(children)@[i] < proxy,
    ensures final(children)@ == old(children)@.update(slot as int, proxy),
        forall|other: int, other_id: usize| other != slot && at_slot(old(children)@, other, other_id)
            ==> at_slot(final(children)@, other, other_id),
{
    /* REPLACE */
    assert forall|other: int, other_id: usize| other != slot && at_slot(old(children)@, other, other_id)
        implies at_slot(children@, other, other_id) by {
        assert(old(children)@[other] < proxy);
        assert forall|i: int| 0 <= i < other implies #[trigger] children@[i] != other_id by {
            assert(old(children)@[i] != other_id);
        }
    }
}

// Reuse the one-step simulation on an arbitrary suffix beginning at an
// unignored record. The whole-file case has an empty registered table.
fn scan_suffix(rows: &[(Option<u8>, Option<u32>)], forms: &mut HashMap<u32,usize>,
    registered: &HashMap<u32,usize>) -> (found: HashSet<u32>)
    requires hash_map_wf(old(forms)), hash_map_wf(registered), old(forms)@.dom() == registered@.dom(),
    ensures hash_map_wf(final(forms)), hash_set_wf(&found),
        final(forms)@.dom() == registered@.dom().union(found@),
{
    let mut defined = HashSet::new();
    let mut scan_depth = 0usize;
    let mut parser_depth = 0usize;
    let mut pos = 0usize;
    while pos < rows.len()
        invariant
            pos <= rows.len(), scan_depth == parser_depth <= pos,
            hash_map_wf(forms), hash_map_wf(registered), hash_set_wf(&defined),
            forms@.dom() == registered@.dom().union(defined@),
        decreases rows.len()-pos,
    {
        let (first, decoded) = rows[pos];
        agree_step(first, decoded, pos, forms, registered, &mut defined, &mut parser_depth, &mut scan_depth);
        pos += 1;
    }
    defined
}

// Mask sweep: skipped spans cannot cover this or any subsequent start.
spec fn spans(h: Seq<Range<usize>>) -> bool {
    &&& forall|i:int| 0 <= i < h.len() ==> (#[trigger] h[i]).start <= h[i].end
    &&& forall|i:int,j:int| 0 <= i < j < h.len() ==> (#[trigger] h[i]).end <= (#[trigger] h[j]).start
}

spec fn passed(h: Seq<Range<usize>>, c:int, at:int) -> bool {
    &&& 0 <= c <= h.len()
    &&& forall|i:int| 0 <= i < c ==> (#[trigger] h[i]).end <= at
}

spec fn clear(h: Seq<Range<usize>>, at:int) -> bool {
    forall|i:int| 0 <= i < h.len() ==> !((#[trigger] h[i]).start <= at < h[i].end)
}

fn visible_start(hidden: &[Range<usize>], cursor: &mut usize, start: usize) -> (ok:bool)
    requires spans(hidden@), passed(hidden@,*old(cursor) as int,start as int),
    ensures ok == clear(hidden@,start as int), *old(cursor) <= *final(cursor),
        passed(hidden@,*final(cursor) as int,start as int),
        forall|next:int| next >= start ==> passed(hidden@,*final(cursor) as int,next),
{
    /* MASK */
}

// If each emitted range lies in the consumed source interval, the resulting
// sequence satisfies the sweep precondition even when ranges are empty.
proof fn emit_span(h: Seq<Range<usize>>, old_at:usize, new_at:usize, r:Range<usize>)
    requires spans(h), passed(h,h.len() as int,old_at as int), old_at <= r.start <= r.end <= new_at,
    ensures spans(h.push(r)), passed(h.push(r),h.len() as int +1,new_at as int),
{
    assert forall|i:int,j:int| 0 <= i < j < h.push(r).len() implies
        (#[trigger] h.push(r)[i]).end <= (#[trigger] h.push(r)[j]).start by {
        assert(h.push(r)[i] == h[i]);
        if j < h.len() { assert(h.push(r)[j] == h[j]); }
    }
}

// The same lexical rule is used at scan and publication. The only distinction
// is that the final scalar is published without lookahead.
#[derive(Clone,Copy)]
struct Class { alpha:bool, combining:bool, spacing:bool }

fn accepted(ch:Class, in_word:bool, next_alpha:bool) -> (yes:bool)
    ensures yes == ok_char(ch,in_word,next_alpha),
{
    /* CLASS */
}

// Adapter for the tokenizer's contiguous run. All nonlast characters
// retain the same lookahead. Index i is a scalar index, not a byte column.
spec fn ok_char(ch:Class, inside:bool, next:bool)->bool {
    ch.alpha || (inside && ch.combining) || (ch.spacing && (inside || next))
}

spec fn in_token(a:Seq<Class>, lo:int, hi:int)->bool {
    &&& 0 <= lo < hi <= a.len()
    &&& forall|i:int| lo <= i < hi ==> ok_char(#[trigger] a[i], i > lo, i+1 < a.len() && a[i+1].alpha)
    &&& hi < a.len() ==> !ok_char(a[hi],true,hi+1 < a.len() && a[hi+1].alpha)
}
proof fn token_valid(a:Seq<Class>,lo:int,hi:int)
    requires in_token(a,lo,hi),
    ensures forall|i:int| lo <= i < hi ==> ok_char(#[trigger] a[i],i>lo,i+1 < hi && a[i+1].alpha),
{
    assert forall|i:int| lo <= i < hi implies ok_char(#[trigger] a[i],i>lo,i+1 < hi && a[i+1].alpha) by {
        if i+1 == hi && hi < a.len() { assert(!a[hi].alpha); }
    }
}

fn window(selected: usize, n:usize) -> (window:(usize,usize,usize))
    requires selected < n <= isize::MAX,
    ensures window.0 <= selected < window.1 <= n,
        window.1 - window.0 <= 7,
        window.2 + window.0 == selected,
        window.2 < window.1 - window.0,
{
    /* WINDOW */
}

// Standard char_indices is represented by the classes in scalar order. Use
// a separate EOF flush, equivalent to the scanner's sentinel space.
spec fn open_run(a:Seq<Class>, start:Option<usize>, end:int) -> bool {
    match start {
        None => true,
        Some(lo) => lo < end && forall|i:int| lo <= i < end ==>
            ok_char(#[trigger] a[i],i>lo,i+1 < a.len() && a[i+1].alpha),
    }
}

fn scan_words(a:&[Class]) {
    let mut start:Option<usize> = None;
    let mut index = 0usize;
    while index < a.len()
        invariant index <= a.len(), open_run(a@,start,index as int),
        decreases a.len() - index,
    {
        let ch = a[index];
        let rest = index+1 < a.len() && a[index+1].alpha;
        let ghost before = start;
        /* SCAN */
        proof {
            if let Some(lo) = start {
                assert forall|i:int| lo <= i < index+1 implies
                    ok_char(#[trigger] a@[i],i>lo,i+1 < a.len() && a@[i+1].alpha) by {
                    if i < index { assert(before == Some(lo)); }
                }
            }
        }
        index += 1;
    }
    if let Some(lo) = start { proof { token_valid(a@, lo as int, index as int); } }
}

fn contains_cursor(start:usize, length:usize, byte:usize) -> (hit:bool)
    requires start + length <= usize::MAX,
    ensures hit == (start <= byte < start + length),
{
    /* CURSOR */
}

fn wire_length(length:usize) -> (rejected:bool)
    requires length > 0,
    ensures !rejected == (1 <= length <= 128),
{
    /* LENGTH */
}

// Advance over any increasing sequence of starts left after the backslash test.
fn sweep(hidden:&[Range<usize>], starts:&[usize]) -> (cursor:usize)
    requires spans(hidden@), forall|i:int,j:int| 0 <= i < j < starts.len()
        ==> #[trigger] starts@[i] <= #[trigger] starts@[j],
    ensures cursor <= hidden.len(),
{
    let mut cursor = 0;
    let mut i = 0;
    while i < starts.len()
        invariant spans(hidden@), i <= starts.len(), cursor <= hidden.len(),
            i < starts.len() ==> passed(hidden@,cursor as int,starts@[i as int] as int),
            forall|x:int,y:int| 0 <= x < y < starts.len() ==>
                #[trigger] starts@[x] <= #[trigger] starts@[y],
        decreases starts.len()-i,
    {
        let start = &starts[i];
        let keep = /* VISIBLE */;
        assert(keep == clear(hidden@,*start as int));
        i += 1;
    }
    cursor
}
}
