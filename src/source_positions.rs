use crate::SourceLocation;
use std::ops::Range;

// The proof runner opens the Verus annotations while keeping these bodies intact.

// First index whose key is greater than the target.
fn upper_bound<T, F: Fn(&T) -> usize>(values: &[T], target: usize, key: F) -> usize /*verus-result out*/
    /*verus
    requires
        forall |i: int| 0 <= i < values@.len() ==> #[trigger] key.requires((&values@[i],)),
        forall |i: int, j: int, x: usize, y: usize|
            0 <= i <= j < values@.len() &&
            #[trigger] key.ensures((&values@[i],), x) &&
            #[trigger] key.ensures((&values@[j],), y) ==> x <= y,
    ensures
        out <= values.len(),
        forall |i: int, x: usize| 0 <= i < values@.len() &&
            #[trigger] key.ensures((&values@[i],), x) ==> ((i < out) == (x <= target)),
    */
{
    if values.is_empty() {
        return 0;
    }
    let mut base = 0;
    let mut size = values.len();
    while size > 1
    /*verus
    invariant
        0 < size, base + size <= values.len(),
        forall |i: int| 0 <= i < values@.len() ==> #[trigger] key.requires((&values@[i],)),
        forall |i: int, j: int, x: usize, y: usize|
            0 <= i <= j < values@.len() &&
            #[trigger] key.ensures((&values@[i],), x) &&
            #[trigger] key.ensures((&values@[j],), y) ==> x <= y,
        forall |i: int, x: usize| 0 <= i < base &&
            #[trigger] key.ensures((&values@[i],), x) ==> x <= target,
        forall |i: int, x: usize| base + size <= i < values@.len() &&
            #[trigger] key.ensures((&values@[i],), x) ==> x > target,
    decreases size,
    */
    {
        let half = size / 2;
        let mid = base + half;
        base = if key(&values[mid]) <= target {
            mid
        } else {
            base
        };
        size -= half;
    }
    base + if key(&values[base]) <= target { 1 } else { 0 }
}

/// Whether the byte is covered by the sorted, disjoint half-open ranges.
pub(crate) fn contains_byte(ranges: &[Range<usize>], byte: usize) -> bool /*verus-result out*/
    /*verus
    requires well_formed(ranges@), separated(ranges@, false),
    ensures out == covered(ranges@, byte),
    */
{
    let key = |range: &Range<usize>| -> usize /*verus-result start*/
        /*verus
        ensures start == range.start
        */
    { range.start };
    let index = upper_bound(ranges, byte, key);
    /*verus
    proof {
        assert forall|i: int| 0 <= i < ranges@.len() implies
            (i < index) == (#[trigger] ranges@[i].start <= byte) by {
            assert(key.ensures((&ranges@[i],), ranges@[i].start));
        }
        if covered(ranges@, byte) {
            let i = choose|i: int| 0 <= i < ranges@.len() && includes(ranges@[i], byte);
            assert(i < index);
            if i < index - 1 {
                assert(ranges@[i].end <= ranges@[index - 1].start);
                assert(ranges@[index - 1].start <= byte);
                assert(false);
            }
            assert(includes(ranges@[index - 1], byte));
        } else if index > 0 {
            if includes(ranges@[index - 1], byte) {
                assert(covered(ranges@, byte));
                assert(false);
            }
        }
    }
    */
    index > 0 && ranges[index - 1].contains(&byte)
}

/// Merge overlapping and touching ranges in place.
pub(crate) fn merge_hidden_ranges(ranges: &mut Vec<Range<usize>>)
/*verus
requires well_formed(old(ranges)@),
ensures
    well_formed(final(ranges)@),
    separated(final(ranges)@, true),
    separated(old(ranges)@, true) ==> final(ranges)@ == old(ranges)@,
    forall|byte: usize| #[trigger] covered(final(ranges)@, byte) == covered(old(ranges)@, byte),
*/
{
    /*verus let ghost raw = ranges@; */
    let key = |range: &Range<usize>| -> (usize, usize) /*verus-result out*/
        /*verus
        ensures out == (range.start, range.end)
        */
    { (range.start, range.end) };
    ranges.sort_unstable_by_key(key);
    /*verus let ghost sorted = ranges@; */
    /*verus
    proof {
        raw.to_multiset_ensures();
        sorted.to_multiset_ensures();
        assert(<(usize, usize) as OrdSpec>::obeys_cmp_spec());
        assert forall|i: int, j: int| 0 <= i < j < sorted.len() implies
            #[trigger] sorted[i].start <= #[trigger] sorted[j].start by {
            assert(key.ensures((&sorted[i],), (sorted[i].start, sorted[i].end)));
            assert(key.ensures((&sorted[j],), (sorted[j].start, sorted[j].end)));
            assert(vstd::std_specs::slice::key_le(key, sorted[i], sorted[j]));
        }
        assert forall|i: int| 0 <= i < sorted.len() implies
            #[trigger] sorted[i].start <= sorted[i].end by {
            assert(sorted.contains(sorted[i]));
            assert(sorted.to_multiset().count(sorted[i]) > 0);
            assert(raw.to_multiset().count(sorted[i]) > 0);
            assert(raw.contains(sorted[i]));
            let j = choose|j: int| 0 <= j < raw.len() && raw[j] == sorted[i];
            assert(raw[j].start <= raw[j].end);
        }
        if separated(raw, true) {
            separated_sort_is_identity(raw, sorted);
        }
    }
    */
    let mut count = 0;
    let mut index = 0;
    while index < ranges.len()
    /*verus
    invariant
        count <= index <= ranges@.len() == sorted.len(),
        sorted.to_multiset() == raw.to_multiset(),
        well_formed(sorted),
        separated(raw, true) ==> (
            sorted == raw && count == index &&
            ranges@.take(count as int) == sorted.take(index as int)
        ),
        forall|i: int, j: int| 0 <= i < j < sorted.len() ==>
            #[trigger] sorted[i].start <= #[trigger] sorted[j].start,
        forall|i: int| index <= i < sorted.len() ==>
            #[trigger] ranges@[i] == sorted[i],
        well_formed(ranges@.take(count as int)),
        separated(ranges@.take(count as int), true),
        forall|i: int, j: int| 0 <= i < count <= index <= j < sorted.len() ==>
            #[trigger] ranges@[i].start <= #[trigger] sorted[j].start,
        forall|byte: usize| #[trigger] covered(ranges@.take(count as int), byte)
            == covered(sorted.take(index as int), byte),
    decreases ranges.len() - index,
    */
    {
        /*verus let ghost old_prefix = ranges@.take(count as int); */
        /*verus let ghost retained = count; */
        /*verus let ghost next = sorted[index as int]; */
        /*verus
        proof {
            assert(ranges@[index as int] == next);
        }
        */
        if count > 0 && ranges[index].start <= ranges[count - 1].end {
            /*verus
            proof {
                if separated(raw, true) {
                    assert(ranges@[count - 1] == sorted[index - 1]);
                    assert(sorted[index - 1].end < sorted[index as int].start);
                    assert(false);
                }
            }
            */
            ranges[count - 1].end = ranges[count - 1].end.max(ranges[index].end);
            /*verus
            proof {
                let end = ranges@[count - 1].end;
                assert(end == if old_prefix.last().end >= next.end { old_prefix.last().end } else { next.end });
                assert(ranges@.take(count as int) =~= old_prefix.update(count - 1, old_prefix.last().start..end));
                assert forall|byte: usize| #[trigger] covered(ranges@.take(count as int), byte)
                    == (covered(old_prefix, byte) || includes(next, byte)) by {
                    extend_last_coverage(old_prefix, next, end, byte);
                }
            }
            */
        } else {
            ranges[count] = ranges[index].start..ranges[index].end;
            count += 1;
            /*verus
            proof {
                assert(ranges@.take(count as int) =~= old_prefix.push(next));
                assert forall|byte: usize| #[trigger] covered(ranges@.take(count as int), byte)
                    == (covered(old_prefix, byte) || includes(next, byte)) by {
                    prefix_append_coverage(old_prefix, next, byte);
                }
                if retained > 0 {
                    assert(old_prefix.last().end < next.start);
                }
            }
            */
        }
        /*verus
        proof {
            assert(sorted.take(index + 1) =~= sorted.take(index as int).push(next));
            assert forall|byte: usize| #[trigger] covered(ranges@.take(count as int), byte)
                == covered(sorted.take(index + 1), byte) by {
                prefix_append_coverage(sorted.take(index as int), next, byte);
            }
        }
        */
        index += 1;
    }
    ranges.truncate(count);
    /*verus
    proof {
        assert(sorted.take(sorted.len() as int) =~= sorted);
        assert forall|byte: usize| #[trigger] covered(ranges@, byte) == covered(raw, byte) by {
            same_multiset_coverage(sorted, raw, byte);
        }
    }
    */
}

/// Byte offsets of line starts, including the empty line after a terminal LF.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LineIndex(Vec<usize>);

impl LineIndex {
    pub(crate) fn new(source: &str) -> Self /*verus-result out*/
        /*verus
        ensures
            out.0@ == lf_starts(source.spec_bytes(), source.spec_bytes().len() as int),
            ordered_starts(out.0@),
        */ {
        let bytes = source.as_bytes();
        let mut starts = Vec::new();
        starts.push(0);
        let mut i = 0;
        while i < bytes.len()
        /*verus
        invariant i <= bytes@.len(), starts@ == lf_starts(bytes@, i as int),
        decreases bytes.len() - i,
        */
        {
            if bytes[i] == b'\n' {
                starts.push(i + 1);
            }
            /*verus proof { reveal(lf_starts); } */
            i += 1;
        }
        /*verus proof { lf_start_facts(bytes@, bytes@.len() as int); } */
        Self(starts)
    }

    /// Zero-based row containing the byte.
    pub(crate) fn row_of(&self, byte: usize) -> usize /*verus-result out*/
        /*verus
        requires ordered_starts(self.0@),
        ensures
            out < self.0@.len() || self.0@.len() == 0 && out == 0,
            self.0@.len() > 0 ==> self.0@[out as int] <= byte,
            forall|i: int| out < i < self.0@.len() ==> #[trigger] self.0@[i] > byte,
        */ {
        let key = |value: &usize| -> usize /*verus-result out*/
            /*verus
            ensures out == *value
            */
        { *value };
        let index = upper_bound(&self.0, byte, key);
        /*verus
        proof {
            assert forall|i: int| 0 <= i < self.0@.len() implies
                (i < index) == (#[trigger] self.0@[i] <= byte) by {
                assert(key.ensures((&self.0@[i],), self.0@[i]));
            }
        }
        */
        index.saturating_sub(1)
    }

    /// Zero-based row and byte column.
    pub(crate) fn line_col(&self, byte: usize) -> (usize, usize) /*verus-result out*/
        /*verus
        requires ordered_starts(self.0@),
        ensures
            self.0@.len() == 0 ==> out == (0usize, byte),
            self.0@.len() > 0 ==> (
                out.0 < self.0@.len() && out.1 == byte - self.0@[out.0 as int] &&
                self.0@[out.0 as int] <= byte &&
                forall|i: int| out.0 < i < self.0@.len() ==> #[trigger] self.0@[i] > byte
            ),
        */ {
        let row = self.row_of(byte);
        let start = match self.0.as_slice().get(row) {
            Some(offset) => *offset,
            None => 0,
        };
        (row, byte - start)
    }

    /// Byte of a zero-based row start, clamped to the supplied length.
    pub(crate) fn row_start(&self, row: usize, len: usize) -> usize /*verus-result out*/
        /*verus
        ensures out == if row < self.0@.len() { self.0@[row as int] } else { len },
        */ {
        match self.0.as_slice().get(row) {
            Some(offset) => *offset,
            None => len,
        }
    }
}

#[allow(
    clippy::needless_as_bytes,
    reason = "Verus models the byte slice length"
)]
pub(crate) fn apply_compiler_column(
    target: &mut SourceLocation,
    text: &str,
    compiler_column: usize,
)
/*verus
ensures
    final(target).file == old(target).file,
    final(target).line == old(target).line,
    final(target).precise == old(target).precise,
    compiler_column > 1 && valid_utf8(text.spec_bytes()) &&
        is_char_boundary(text.spec_bytes(), compiler_column as int - 1) ==>
        final(target).byte_column == compiler_column - 1,
    match if compiler_column > 1 {
        prescribed_prefix(text@, compiler_column as int - 1)
    } else { None } {
        None => *final(target) == *old(target),
        Some(prefix) => {
            &&& final(target).byte_column == prefix_bytes(text@, prefix)
            &&& valid_utf8(text.spec_bytes())
            &&& is_char_boundary(text.spec_bytes(), final(target).byte_column as int)
            &&& final(target).column == prefix_utf16(text@, prefix) + 1
            &&& final(target).column_char == prefix + 1
        },
    },
*/
{
    if compiler_column <= 1 {
        return;
    }
    let requested = compiler_column - 1;
    let _text_len = text.as_bytes().len();
    let mut chars = text.chars();
    let mut bytes = 0usize;
    let mut scalars = 0usize;
    let mut utf16 = 0usize;
    /*verus
    proof {
        assert(text.spec_bytes().len() == _text_len);
        assert(text@.take(0) =~= Seq::<char>::empty());
        assert(text@.skip(0) =~= text@);
    }
    */
    loop
    /*verus
    invariant
        compiler_column > 1,
        requested == compiler_column - 1,
        *target == *old(target),
        0 <= scalars < requested <= usize::MAX - 1,
        scalars <= text@.len(),
        text.spec_bytes().len() <= usize::MAX,
        IteratorSpec::remaining(&chars) == text@.skip(scalars as int),
        IteratorSpec::obeys_prophetic_iter_laws(&chars),
        bytes == prefix_bytes(text@, scalars as int),
        utf16 == prefix_utf16(text@, scalars as int),
        scalars <= utf16 <= bytes,
        scalars < bytes ==> utf16 < bytes,
        forall|n: int| 0 <= n <= scalars ==> #[trigger] prefix_bytes(text@, n) != requested,
    decreases text@.len() - scalars,
    */
    {
        let Some(ch) = chars.next() else {
            /*verus
            proof {
                assert(scalars == text@.len());
                compiler_byte_priority(text@, requested as int);
                assert(text.spec_bytes() == encode_utf8(text@));
                assert(prescribed_prefix(text@, requested as int).is_none());
            }
            */
            return;
        };
        let width = ch.len_utf8();
        /*verus
        proof {
            let next = scalars as int + 1;
            assert(scalars < text@.len());
            assert(ch == text@[scalars as int]);
            assert(text@.skip(scalars as int).drop_first() =~= text@.skip(next));
            assert(text@.take(next) =~= text@.take(scalars as int).push(ch));
            encode_utf8_push(text@.take(scalars as int), ch);
            unicode_widths(ch);
            assert(prefix_bytes(text@, next) == bytes + encode_scalar(ch as u32).len());
            if next < text@.len() {
                byte_length_increases(text@, next, text@.len() as int);
            }
            assert(text@.take(text@.len() as int) =~= text@);
            assert(prefix_bytes(text@, next) <= text.spec_bytes().len());
            assert(encode_scalar(ch as u32).len() == width);
            reveal(prefix_utf16);
        }
        */
        bytes += width;
        utf16 += if ch as u32 <= 0xffff { 1 } else { 2 };
        scalars += 1;
        // By the time the scalar count reaches the request, the byte count
        // has reached or passed it. A matching byte offset has priority.
        if bytes == requested || scalars == requested {
            /*verus
            proof {
                chosen_prefix(text@, requested as int, scalars as int);
                compiler_byte_priority(text@, requested as int);
                assert(text.spec_bytes() == encode_utf8(text@));
                prefix_is_utf8_boundary(text@, scalars as int);
                encode_utf8_valid_utf8(text@);
                assert(is_char_boundary(text.spec_bytes(), bytes as int));
                assert(utf16 == prefix_utf16(text@, scalars as int));
            }
            */
            target.byte_column = bytes;
            target.column = utf16 + 1;
            target.column_char = scalars + 1;
            return;
        }
    }
}
impl std::ops::Deref for LineIndex {
    type Target = [usize];

    fn deref(&self) -> &[usize] {
        &self.0
    }
}

/// The standard string iterator supplies the zero-based line bytes.
/*verus
#[verus::trusted]
#[verifier::external_body]
*/
fn nth_rust_line(source: &str, index: usize) -> Option<&str> /*verus-result out*/
    /*verus
    ensures (match out { Some(line) => Some(line.spec_bytes()), None => None }) == rust_line_bytes(source.spec_bytes(), index as int),
    */
{
    source.lines().nth(index)
}

/// Select the one-based source line used for compiler coordinates.
pub(crate) fn compiler_source_line(source: &str, line: u32) -> Option<&str> /*verus-result out*/
    /*verus
    ensures (match out { Some(text) => Some(text.spec_bytes()), None => None }) == if line == 0 {
        None
    } else {
        rust_line_bytes(source.spec_bytes(), line as int - 1)
    },
    */
{
    let index = line.checked_sub(1)?;
    nth_rust_line(source, index as usize)
}

/*verus
#[verus::trusted]
#[verifier::external_body]
*/
fn source_slice(source: &str, start: usize, end: usize) -> &str /*verus-result out*/
    /*verus
    requires
        valid_utf8(source.spec_bytes()),
        start <= end <= source.spec_bytes().len(),
        is_char_boundary(source.spec_bytes(), start as int),
        is_char_boundary(source.spec_bytes(), end as int),
    ensures
        out.spec_bytes() == source.spec_bytes().subrange(start as int, end as int),
    */
{
    &source[start..end]
}

/*verus
#[verus::trusted]
#[verifier::external_body]
*/
fn append_spaces(output: &mut String, count: usize)
/*verus
ensures encode_utf8(final(output)@) == encode_utf8(old(output)@) + Seq::new(count as nat, |_: int| 32u8),
*/
{
    output.extend(std::iter::repeat_n(' ', count));
}

/// Blank alphanumeric scalars within the spans without shifting byte offsets.
#[allow(
    clippy::needless_as_bytes,
    clippy::while_let_loop,
    reason = "Verus models the byte slice length and checks the explicit iterator exit"
)]
pub(crate) fn blank_source_words(source: &str, spans: &[Range<usize>]) -> String /*verus-result out*/
    /*verus
    requires
        valid_utf8(source.spec_bytes()),
        well_formed(spans@),
        separated(spans@, false),
        forall|i: int| 0 <= i < spans@.len() ==>
            (#[trigger] spans@[i]).end <= source.spec_bytes().len() &&
            is_char_boundary(source.spec_bytes(), spans@[i].start as int) &&
            is_char_boundary(source.spec_bytes(), spans@[i].end as int),
    ensures
        encode_utf8(out@).len() == source.spec_bytes().len(),
        forall|i: int| 0 <= i < source.spec_bytes().len() ==>
            (#[trigger] encode_utf8(out@)[i] == 10) == (source.spec_bytes()[i] == 10),
        forall|i: int| 0 <= i < source.spec_bytes().len() &&
            !#[trigger] covered(spans@, i as usize) ==> encode_utf8(out@)[i] == source.spec_bytes()[i],
        valid_utf8(encode_utf8(out@)),
        forall|i: int| 0 <= i <= source.spec_bytes().len() &&
            #[trigger] is_char_boundary(source.spec_bytes(), i) ==> is_char_boundary(encode_utf8(out@), i),
    */
{
    /*verus let ghost bytes = source.spec_bytes(); */
    let len = source.as_bytes().len();
    let mut blanked = String::with_capacity(len);
    let mut at = 0;
    let mut index = 0;
    while index < spans.len()
    /*verus
    invariant
        valid_utf8(bytes), bytes == source.spec_bytes(), bytes.len() == len,
        well_formed(spans@), separated(spans@, false),
        forall|i: int| 0 <= i < spans@.len() ==>
            (#[trigger] spans@[i]).end <= bytes.len() &&
            is_char_boundary(bytes, spans@[i].start as int) &&
            is_char_boundary(bytes, spans@[i].end as int),
        index <= spans@.len(),
        at == if index == 0 { 0 } else { spans@[index - 1].end },
        at <= bytes.len(),
        is_char_boundary(bytes, at as int),
        encode_utf8(blanked@).len() == at,
        mask_prefix(bytes, encode_utf8(blanked@), spans@),
    decreases spans.len() - index,
    */
    {
        let span = &spans[index];
        /*verus let ghost before_gap = blanked@; */
        let gap = source_slice(source, at, span.start);
        blanked.push_str(gap);
        /*verus
        proof {
            encode_utf8_concat(before_gap, gap@);
            assert(gap.spec_bytes() == bytes.subrange(at as int, span.start as int));
            mask_append_piece(bytes, encode_utf8(before_gap), gap.spec_bytes(), spans@);
        }
        */

        let text = source_slice(source, span.start, span.end);
        let mut chars = text.chars();
        /*verus let ghost mut scalars = 0int; */
        /*verus proof { assert(text@.skip(0) =~= text@); } */
        loop
        /*verus
        invariant
            0 <= scalars <= text@.len(),
            index < spans@.len(),
            *span == spans@[index as int],
            span.start <= span.end <= bytes.len() == len,
            text.spec_bytes() == bytes.subrange(span.start as int, span.end as int),
            IteratorSpec::obeys_prophetic_iter_laws(&chars),
            IteratorSpec::remaining(&chars) == text@.skip(scalars),
            encode_utf8(blanked@).len() == span.start + prefix_bytes(text@, scalars),
            mask_prefix(bytes, encode_utf8(blanked@), spans@),
        ensures encode_utf8(blanked@).len() == span.end, mask_prefix(bytes, encode_utf8(blanked@), spans@),
        decreases text@.len() - scalars,
        */
        {
            let Some(ch) = chars.next() else {
                /*verus
                proof {
                    assert(scalars == text@.len());
                    assert(text@.take(scalars) =~= text@);
                    assert(encode_utf8(blanked@).len() == span.end);
                }
                */
                break;
            };
            /*verus let ghost before = blanked@; */
            /*verus let ghost part = encode_scalar(ch as u32); */
            /*verus
            proof {
                let next = scalars + 1;
                assert(ch == text@[scalars]);
                assert(text@.skip(scalars).drop_first() =~= text@.skip(next));
                assert(text@.take(next) =~= text@.take(scalars).push(ch));
                encode_utf8_push(text@.take(scalars), ch);
                encode_utf8_concat(text@.take(next), text@.skip(next));
                assert(text@.take(next) + text@.skip(next) =~= text@);
                assert(prefix_bytes(text@, next) <= text.spec_bytes().len());
                let offset = prefix_bytes(text@, scalars) as int;
                assert(text.spec_bytes().subrange(offset, offset + part.len()) =~= part);
                let pos = encode_utf8(before).len() as int;
                assert(bytes.subrange(pos, pos + part.len()) =~= part);
            }
            */
            if ch.is_alphanumeric() {
                let count = ch.len_utf8();
                append_spaces(&mut blanked, count);
                /*verus
                proof {
                    non_lf_scalar_has_no_lf(ch);
                    let piece = Seq::new(count as nat, |_: int| 32u8);
                    let before = encode_utf8(before);
                    assert forall|i: int| 0 <= i < piece.len() implies
                        (#[trigger] piece[i] == 32 && bytes[before.len() + i] != 10 &&
                         covered(spans@, (before.len() + i) as usize)) by {
                        assert(part[i] == bytes[before.len() + i]);
                        assert(includes(spans@[index as int], (before.len() + i) as usize));
                    }
                    mask_append_piece(bytes, before, piece, spans@);
                }
                */
            } else {
                blanked.push(ch);
                /*verus
                proof {
                    encode_utf8_push(before, ch);
                    mask_append_piece(bytes, encode_utf8(before), part, spans@);
                }
                */
            }
            /*verus proof { scalars = scalars + 1; } */
        }
        at = span.end;
        index += 1;
    }
    /*verus let ghost before_tail = blanked@; */
    /*verus proof { is_char_boundary_start_end_of_seq(bytes); } */
    let tail = source_slice(source, at, len);
    blanked.push_str(tail);
    /*verus
    proof {
        encode_utf8_concat(before_tail, tail@);
        assert(tail.spec_bytes() == bytes.skip(at as int));
        mask_append_piece(bytes, encode_utf8(before_tail), tail.spec_bytes(), spans@);
        encode_utf8_valid_utf8(blanked@);
        masking_keeps_boundaries(bytes, encode_utf8(blanked@), spans@);
    }
    */
    blanked
}
