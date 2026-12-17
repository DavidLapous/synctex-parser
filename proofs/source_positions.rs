spec fn well_formed(ranges: Seq<Range<usize>>) -> bool {
    forall|i: int| 0 <= i < ranges.len() ==> #[trigger] ranges[i].start <= ranges[i].end
}

spec fn separated(ranges: Seq<Range<usize>>, strict: bool) -> bool {
    forall|i: int, j: int| #![trigger ranges[i], ranges[j]]
        0 <= i < j < ranges.len() ==> if strict {
            ranges[i].end < ranges[j].start
        } else {
            ranges[i].end <= ranges[j].start
        }
}

spec fn includes(range: Range<usize>, byte: usize) -> bool {
    range.start <= byte < range.end
}

spec fn covered(ranges: Seq<Range<usize>>, byte: usize) -> bool {
    exists|i: int| 0 <= i < ranges.len() && #[trigger] includes(ranges[i], byte)
}

proof fn prefix_append_coverage(s: Seq<Range<usize>>, next: Range<usize>, byte: usize)
    ensures covered(s.push(next), byte) == (covered(s, byte) || includes(next, byte)),
{
    let t = s.push(next);
    if covered(t, byte) {
        let i = choose|i: int| 0 <= i < t.len() && includes(t[i], byte);
        if i < s.len() {
            assert(t[i] == s[i]);
            assert(covered(s, byte));
        }
    }
    if includes(next, byte) {
        assert(t[s.len() as int] == next);
        assert(covered(t, byte));
    }
    if covered(s, byte) {
        let i = choose|i: int| 0 <= i < s.len() && includes(s[i], byte);
        assert(t[i] == s[i]);
        assert(covered(t, byte));
    }
}

proof fn extend_last_coverage(
    s: Seq<Range<usize>>,
    next: Range<usize>,
    end: usize,
    byte: usize,
)
    requires
        s.len() > 0,
        s.last().start <= next.start <= s.last().end,
        next.start <= next.end,
        end == if s.last().end >= next.end { s.last().end } else { next.end },
    ensures covered(s.update(s.len() - 1, s.last().start..end), byte)
        == (covered(s, byte) || includes(next, byte)),
{
    let last = s.len() - 1;
    let t = s.update(last, s.last().start..end);
    assert(includes(t[last], byte) == (includes(s[last], byte) || includes(next, byte)));
    if covered(t, byte) {
        let i = choose|i: int| 0 <= i < t.len() && includes(t[i], byte);
        if i != last {
            assert(t[i] == s[i]);
        }
        if includes(s[i], byte) {
            assert(covered(s, byte));
        }
    }
    if includes(next, byte) {
        assert(includes(t[last], byte));
        assert(covered(t, byte));
    }
    if covered(s, byte) {
        let i = choose|i: int| 0 <= i < s.len() && includes(s[i], byte);
        assert(includes(t[i], byte));
        assert(covered(t, byte));
    }
}

proof fn same_multiset_coverage(a: Seq<Range<usize>>, b: Seq<Range<usize>>, byte: usize)
    requires a.to_multiset() == b.to_multiset(),
    ensures covered(a, byte) == covered(b, byte),
{
    a.to_multiset_ensures();
    b.to_multiset_ensures();
    if covered(a, byte) {
        let i = choose|i: int| 0 <= i < a.len() && includes(a[i], byte);
        assert(a.contains(a[i]));
        assert(a.to_multiset().count(a[i]) > 0);
        assert(b.to_multiset().count(a[i]) > 0);
        assert(b.contains(a[i]));
        let j = choose|j: int| 0 <= j < b.len() && b[j] == a[i];
        assert(includes(b[j], byte));
        assert(covered(b, byte));
    }
    if covered(b, byte) {
        let j = choose|j: int| 0 <= j < b.len() && includes(b[j], byte);
        assert(b.contains(b[j]));
        assert(b.to_multiset().count(b[j]) > 0);
        assert(a.to_multiset().count(b[j]) > 0);
        assert(a.contains(b[j]));
        let i = choose|i: int| 0 <= i < a.len() && a[i] == b[j];
        assert(includes(a[i], byte));
        assert(covered(a, byte));
    }
}

spec fn lf_prefix_count(bytes: Seq<u8>, end: int) -> nat
    recommends 0 <= end <= bytes.len(),
    decreases end,
{
    if end <= 0 {
        0
    } else {
        lf_prefix_count(bytes, end - 1) + if bytes[end - 1] == 10 { 1nat } else { 0nat }
    }
}

spec fn last_line_start(bytes: Seq<u8>, end: int) -> int
    recommends 0 <= end <= bytes.len(),
    decreases end,
{
    if end <= 0 {
        0
    } else if bytes[end - 1] == 10 {
        end
    } else {
        last_line_start(bytes, end - 1)
    }
}

#[verus::trusted(spec)]
spec fn lf_starts(bytes: Seq<u8>, end: int) -> Seq<usize>
    recommends 0 <= end <= bytes.len(),
    decreases end,
{
    if end <= 0 {
        seq![0usize]
    } else {
        let preceding = lf_starts(bytes, end - 1);
        if bytes[end - 1] == 10 { preceding.push(end as usize) } else { preceding }
    }
}

spec fn ordered_starts(starts: Seq<usize>) -> bool {
    &&& (starts.len() == 0 || starts[0] == 0)
    &&& forall|i: int, j: int| 0 <= i < j < starts.len() ==>
        #[trigger] starts[i] < #[trigger] starts[j]
}

proof fn lf_start_facts(bytes: Seq<u8>, end: int)
    requires 0 <= end <= bytes.len() <= usize::MAX,
    ensures
        lf_starts(bytes, end).len() == lf_prefix_count(bytes, end) + 1,
        lf_starts(bytes, end).last() == last_line_start(bytes, end),
        ordered_starts(lf_starts(bytes, end)),
        forall|i: int| 0 <= i < lf_starts(bytes, end).len() ==>
            #[trigger] lf_starts(bytes, end)[i] <= end,
    decreases end,
{
    reveal(lf_starts);
    reveal(lf_prefix_count);
    reveal(last_line_start);
    if end > 0 {
        lf_start_facts(bytes, end - 1);
        let prev = lf_starts(bytes, end - 1);
        let starts = lf_starts(bytes, end);
        if bytes[end - 1] == 10 {
            assert(starts == prev.push(end as usize));
            assert(starts[0] == prev[0]);
            assert(starts[prev.len() as int] == end);
            assert forall|i: int, j: int| 0 <= i < j < starts.len() implies
                #[trigger] starts[i] < #[trigger] starts[j] by {
                assert(starts[i] == prev[i]);
                if j < prev.len() {
                    assert(starts[j] == prev[j]);
                } else {
                    assert(starts[j] == end);
                }
            }
        }
    }
}

proof fn lf_is_prefix(bytes: Seq<u8>, byte: int, end: int)
    requires 0 <= byte <= end <= bytes.len() <= usize::MAX,
    ensures
        lf_starts(bytes, byte).len() <= lf_starts(bytes, end).len(),
        lf_starts(bytes, end).take(lf_starts(bytes, byte).len() as int) == lf_starts(bytes, byte),
        forall|i: int| 0 <= i < lf_starts(bytes, end).len() ==>
            (i < lf_starts(bytes, byte).len()) == (#[trigger] lf_starts(bytes, end)[i] <= byte),
    decreases end - byte,
{
    if end == byte {
        lf_start_facts(bytes, byte);
    } else {
        lf_is_prefix(bytes, byte, end - 1);
        reveal(lf_starts);
        let prefix = lf_starts(bytes, byte);
        let prev = lf_starts(bytes, end - 1);
        let whole = lf_starts(bytes, end);
        if bytes[end - 1] == 10 {
            assert(whole == prev.push(end as usize));
            assert(whole.take(prefix.len() as int) =~= prev.take(prefix.len() as int));
            assert forall|i: int| 0 <= i < whole.len() implies
                (i < prefix.len()) == (#[trigger] whole[i] <= byte) by {
                if i < prev.len() {
                    assert(whole[i] == prev[i]);
                } else {
                    assert(whole[i] == end);
                }
            }
        }
    }
}

proof fn line_col_is_lf_rank(
    bytes: Seq<u8>,
    index: Seq<usize>,
    byte: usize,
    row: usize,
    column: usize,
)
    requires
        bytes.len() <= usize::MAX,
        byte <= bytes.len(),
        index == lf_starts(bytes, bytes.len() as int),
        row < index.len(),
        index[row as int] <= byte,
        forall|i: int| row < i < index.len() ==> #[trigger] index[i] > byte,
        column == byte - index[row as int],
    ensures
        row == lf_prefix_count(bytes, byte as int),
        column == byte - last_line_start(bytes, byte as int),
{
    lf_is_prefix(bytes, byte as int, bytes.len() as int);
    lf_start_facts(bytes, byte as int);
    let prefix = lf_starts(bytes, byte as int);
    assert(row < prefix.len());
    if row + 1 < prefix.len() {
        assert(index[row + 1] <= byte);
        assert(index[row + 1] > byte);
    }
    assert(row + 1 == prefix.len());
    assert(index[row as int] == prefix.last());
}

spec fn prefix_bytes(chars: Seq<char>, scalars: int) -> nat {
    encode_utf8(chars.take(scalars)).len()
}

spec fn prefix_utf16(chars: Seq<char>, scalars: int) -> nat
    recommends 0 <= scalars <= chars.len(),
    decreases scalars,
{
    if scalars <= 0 { 0 } else {
        prefix_utf16(chars, scalars - 1) + if chars[scalars - 1] as u32 <= 0xffff { 1nat } else { 2nat }
    }
}

spec fn prescribed_prefix(chars: Seq<char>, requested: int) -> Option<int> {
    if exists|n: int| 0 <= n <= chars.len() && #[trigger] prefix_bytes(chars, n) == requested {
        Some(choose|n: int| 0 <= n <= chars.len() && prefix_bytes(chars, n) == requested)
    } else if 0 <= requested <= chars.len() {
        Some(requested)
    } else {
        None
    }
}

proof fn byte_length_increases(chars: Seq<char>, a: int, b: int)
    requires 0 <= a < b <= chars.len(),
    ensures prefix_bytes(chars, a) < prefix_bytes(chars, b),
{
    lemma_encode_utf8_len_strictly_monotonic(chars, a, b);
}

proof fn unicode_widths(ch: char)
    ensures
        encode_scalar(ch as u32).len() >= 1,
        ch as u32 > 0x7f ==> encode_scalar(ch as u32).len() >= 2,
        ch as u32 > 0xffff ==> encode_scalar(ch as u32).len() == 4,
        (ch as u32 <= 0x7f) == (encode_scalar(ch as u32).len() == 1),
{
    char_is_scalar(ch);
}

proof fn chosen_prefix(chars: Seq<char>, request: int, scalars: int)
    requires
        0 < scalars <= chars.len(),
        request > 0,
        prefix_bytes(chars, scalars) == request || scalars == request,
        scalars <= prefix_bytes(chars, scalars),
        forall|n: int| 0 <= n < scalars ==> #[trigger] prefix_bytes(chars, n) != request,
    ensures prescribed_prefix(chars, request) == Some(scalars),
{
    if prefix_bytes(chars, scalars) == request {
        let chosen = prescribed_prefix(chars, request).unwrap();
        assert(0 <= chosen <= chars.len());
        if chosen < scalars {
            byte_length_increases(chars, chosen, scalars);
        } else if chosen > scalars {
            byte_length_increases(chars, scalars, chosen);
        }
    } else {
        assert forall|n: int| 0 <= n <= chars.len() implies
            #[trigger] prefix_bytes(chars, n) != request by {
            if n > scalars { byte_length_increases(chars, scalars, n); }
        }
    }
}

proof fn prefix_is_utf8_boundary(chars: Seq<char>, n: int)
    requires 0 <= n <= chars.len(),
    ensures is_char_boundary(encode_utf8(chars), prefix_bytes(chars, n) as int),
    decreases n,
{
    encode_utf8_valid_utf8(chars);
    if n > 0 {
        let rest = chars.drop_first();
        let head_bytes = encode_scalar(chars[0] as u32);
        prefix_is_utf8_boundary(rest, n - 1);
        assert(chars.take(n).drop_first() =~= rest.take(n - 1));
        encode_utf8_first_scalar(chars);
        reveal_with_fuel(is_char_boundary, 2);
        assert(pop_first_scalar(encode_utf8(chars)) =~= encode_utf8(rest));
        assert(prefix_bytes(chars, n) == head_bytes.len() + prefix_bytes(rest, n - 1));
    }
}

proof fn utf8_boundary_is_prefix(chars: Seq<char>, offset: int)
    requires
        is_char_boundary(encode_utf8(chars), offset),
    ensures exists|n: int| 0 <= n <= chars.len() && #[trigger] prefix_bytes(chars, n) == offset,
    decreases chars.len(),
{
    let bytes = encode_utf8(chars);
    encode_utf8_valid_utf8(chars);
    if offset == 0 {
        assert(chars.take(0) =~= Seq::<char>::empty());
        assert(prefix_bytes(chars, 0) == 0);
    } else {
        reveal_with_fuel(is_char_boundary, 2);
        assert(0 < offset <= bytes.len());
        assert(chars.len() > 0);
        encode_utf8_first_scalar(chars);
        let rest = chars.drop_first();
        let width = encode_scalar(chars[0] as u32).len();
        assert(pop_first_scalar(bytes) =~= encode_utf8(rest));
        assert(is_char_boundary(encode_utf8(rest), offset - width));
        utf8_boundary_is_prefix(rest, offset - width);
        let n = choose|n: int| 0 <= n <= rest.len() && prefix_bytes(rest, n) == offset - width;
        assert(0 <= n + 1 <= chars.len());
        assert(chars.take(n + 1).drop_first() =~= rest.take(n));
        assert(prefix_bytes(chars, n + 1) == offset);
    }
}

proof fn compiler_byte_priority(chars: Seq<char>, requested: int)
    requires requested > 0,
    ensures
        match prescribed_prefix(chars, requested) {
            Some(prefix) => {
                &&& 0 <= prefix <= chars.len()
                &&& if is_char_boundary(encode_utf8(chars), requested) {
                    prefix_bytes(chars, prefix) == requested
                } else {
                    prefix == requested
                }
            },
            None => !is_char_boundary(encode_utf8(chars), requested) && requested > chars.len(),
        },
{
    let bytes = encode_utf8(chars);
    encode_utf8_valid_utf8(chars);
    if is_char_boundary(bytes, requested) {
        utf8_boundary_is_prefix(chars, requested);
    } else if exists|n: int| 0 <= n <= chars.len() && #[trigger] prefix_bytes(chars, n) == requested {
        let n = choose|n: int| 0 <= n <= chars.len() && prefix_bytes(chars, n) == requested;
        prefix_is_utf8_boundary(chars, n);
    }
}


// Compose the public executable line lookups with the independent LF-prefix specification.
fn line_index_contract(source: &str, byte: usize) -> (out: (usize, usize))
    requires byte <= source.spec_bytes().len(),
    ensures
        out.0 == lf_prefix_count(source.spec_bytes(), byte as int),
        out.1 == byte - last_line_start(source.spec_bytes(), byte as int),
{
    let source_len = source.as_bytes().len();
    let index = LineIndex::new(source);
    let out = index.line_col(byte);
    proof {
        let bytes = source.spec_bytes();
        assert(bytes.len() == source_len);
        lf_start_facts(bytes, bytes.len() as int);
        line_col_is_lf_rank(bytes, index.0@, byte, out.0, out.1);
    }
    out
}

// Compose the executable union-preservation and predecessor contracts.
fn hidden_range_membership_contract(ranges: &mut Vec<Range<usize>>, byte: usize) -> (out: bool)
    requires well_formed(old(ranges)@),
    ensures out == covered(old(ranges)@, byte),
{
    let ghost original = ranges@;
    merge_hidden_ranges(ranges);
    proof {
        assert(separated(ranges@, false));
        assert(covered(ranges@, byte) == covered(original, byte));
    }
    contains_byte(ranges, byte)
}

// Model only the standard str::lines().nth operation. A trailing LF does not
// create an extra line here, and CR is stripped only as part of CRLF.
#[verus::trusted]
spec fn rust_line_bytes(bytes: Seq<u8>, index: int) -> Option<Seq<u8>> {
    let starts = lf_starts(bytes, bytes.len() as int);
    if 0 <= index < starts.len() && starts[index] < bytes.len() {
        let start = starts[index] as int;
        if index + 1 < starts.len() {
            let lf = starts[index + 1] as int - 1;
            let end = if start < lf && bytes[lf - 1] == 13 { lf - 1 } else { lf };
            Some(bytes.subrange(start, end))
        } else {
            Some(bytes.skip(start))
        }
    } else {
        None
    }
}

// Compose the parser's selected line and its verified column update.
fn compiler_coordinates_contract(
    source: &str,
    target: &mut SourceLocation,
    compiler_column: usize,
)
    ensures
        final(target).file == old(target).file,
        final(target).line == old(target).line,
        final(target).precise == old(target).precise,
        match if old(target).line == 0 {
            None
        } else {
            rust_line_bytes(source.spec_bytes(), old(target).line as int - 1)
        } {
            None => *final(target) == *old(target),
            Some(bytes) => match if compiler_column > 1 {
                prescribed_prefix(decode_utf8(bytes), compiler_column as int - 1)
            } else { None } {
                None => *final(target) == *old(target),
                Some(prefix) => {
                    &&& final(target).byte_column == prefix_bytes(decode_utf8(bytes), prefix)
                    &&& final(target).column == prefix_utf16(decode_utf8(bytes), prefix) + 1
                    &&& final(target).column_char == prefix + 1
                },
            },
        },
{
    if let Some(text) = compiler_source_line(source, target.line) {
        proof { encode_utf8_decode_utf8(text@); }
        apply_compiler_column(target, text, compiler_column);
    }
}

proof fn separated_sort_is_identity(source: Seq<Range<usize>>, sorted: Seq<Range<usize>>)
    requires
        well_formed(source),
        separated(source, true),
        source.to_multiset() == sorted.to_multiset(),
        forall|i: int, j: int| 0 <= i < j < sorted.len() ==>
            #[trigger] sorted[i].start <= #[trigger] sorted[j].start,
    ensures source == sorted,
    decreases source.len(),
{
    source.to_multiset_ensures();
    sorted.to_multiset_ensures();
    assert(source.len() == sorted.len());
    if source.len() > 0 {
        let first = source[0];
        let other = sorted[0];
        assert(source.to_multiset().count(first) > 0) by { assert(source.contains(first)); }
        assert(sorted.to_multiset().count(other) > 0) by { assert(sorted.contains(other)); }
        assert(sorted.contains(first));
        assert(source.contains(other));
        let i = choose|i: int| 0 <= i < sorted.len() && sorted[i] == first;
        let j = choose|j: int| 0 <= j < source.len() && source[j] == other;
        assert(other.start <= first.start) by { if i > 0 { assert(sorted[0].start <= sorted[i].start); } }
        if j > 0 {
            assert(first.end < source[j].start);
            assert(false);
        }
        assert(first == other);
        assert(source.remove(0) =~= source.drop_first());
        assert(sorted.remove(0) =~= sorted.drop_first());
        assert(source.remove(0).to_multiset() =~= source.to_multiset().remove(first));
        assert(sorted.remove(0).to_multiset() =~= sorted.to_multiset().remove(other));
        separated_sort_is_identity(source.drop_first(), sorted.drop_first());
        assert forall|i: int| 0 <= i < source.len() implies source[i] == sorted[i] by {
            if i > 0 {
                assert(source[i] == source.drop_first()[i - 1]);
                assert(sorted[i] == sorted.drop_first()[i - 1]);
            }
        }
        assert(source =~= sorted);
    } else {
        assert(source =~= sorted);
    }
}

fn normalization_idempotence(ranges: &mut Vec<Range<usize>>)
    requires well_formed(old(ranges)@),
    ensures separated(final(ranges)@, true),
{
    merge_hidden_ranges(ranges);
    let ghost normalized = ranges@;
    merge_hidden_ranges(ranges);
    proof { assert(ranges@ == normalized); }
}

#[verus::trusted]
pub assume_specification[String::with_capacity](_capacity: usize) -> (out: String)
    ensures out@ == Seq::<char>::empty(),
;

#[verus::trusted]
pub assume_specification[char::is_alphanumeric](ch: char) -> (out: bool)
    ensures out ==> ch != '\n',
;

spec fn mask_prefix(source: Seq<u8>, masked: Seq<u8>, spans: Seq<Range<usize>>) -> bool {
    &&& masked.len() <= source.len()
    &&& forall|i: int| 0 <= i < masked.len() ==>
        #[trigger] masked[i] == source[i] ||
        (masked[i] == 32 && source[i] != 10 && covered(spans, i as usize))
}

proof fn mask_append_piece(
    source: Seq<u8>,
    before: Seq<u8>,
    piece: Seq<u8>,
    spans: Seq<Range<usize>>,
)
    requires
        mask_prefix(source, before, spans),
        before.len() + piece.len() <= source.len(),
        forall|i: int| 0 <= i < piece.len() ==>
            #[trigger] piece[i] == source[before.len() + i] ||
            (piece[i] == 32 && source[before.len() + i] != 10 &&
                covered(spans, (before.len() + i) as usize)),
    ensures mask_prefix(source, before + piece, spans),
{
    let joined = before + piece;
    assert forall|i: int| 0 <= i < joined.len() implies
        #[trigger] joined[i] == source[i] ||
        (joined[i] == 32 && source[i] != 10 && covered(spans, i as usize)) by {
        if i < before.len() {
            assert(joined[i] == before[i]);
        } else {
            assert(joined[i] == piece[i - before.len()]);
        }
    }
}

proof fn non_lf_scalar_has_no_lf(ch: char)
    requires ch != '\n',
    ensures
        forall|i: int| 0 <= i < encode_scalar(ch as u32).len() ==>
            #[trigger] encode_scalar(ch as u32)[i] != 10,
{
    let chars = seq![ch];
    let bytes = encode_scalar(ch as u32);
    reveal_with_fuel(encode_utf8, 2);
    assert(chars.drop_first() =~= Seq::<char>::empty());
    assert(encode_utf8(chars) =~= bytes);
    encode_utf8_first_scalar(chars);
    char_u32_cast(ch, ch as u32);
    assert forall|i: int| 0 <= i < bytes.len() implies #[trigger] bytes[i] != 10 by {
        if i == 0 {
            if bytes[0] == 10 {
                assert(is_leading_byte_width_1(10));
                assert(codepoint_width_1(10) == 10) by (compute);
                assert(decode_first_scalar(bytes) == 10);
                assert(ch == '\n');
            }
        } else {
            assert(valid_leading_and_continuation_bytes_first_codepoint(bytes));
            assert(is_continuation_byte(bytes[i]));
            assert(!is_continuation_byte(10));
        }
    }
}

proof fn masking_keeps_boundaries(source: Seq<u8>, masked: Seq<u8>, spans: Seq<Range<usize>>)
    requires
        valid_utf8(source), valid_utf8(masked),
        source.len() == masked.len(),
        mask_prefix(source, masked, spans),
    ensures
        forall|i: int| 0 <= i <= source.len() &&
            #[trigger] is_char_boundary(source, i) ==> is_char_boundary(masked, i),
{
    assert forall|i: int| 0 <= i <= source.len() &&
        #[trigger] is_char_boundary(source, i) implies is_char_boundary(masked, i) by {
        if i == source.len() {
            is_char_boundary_start_end_of_seq(masked);
        } else {
            is_char_boundary_iff_not_is_continuation_byte(source, i);
            is_char_boundary_iff_not_is_continuation_byte(masked, i);
            assert(masked[i] == source[i] || masked[i] == 32);
            assert(!is_continuation_byte(32));
        }
    }
}

proof fn same_lf_offsets_have_same_starts(a: Seq<u8>, b: Seq<u8>, end: int)
    requires
        0 <= end <= a.len() == b.len(),
        forall|i: int| 0 <= i < end ==> (#[trigger] a[i] == 10) == (#[trigger] b[i] == 10),
    ensures lf_starts(a, end) == lf_starts(b, end),
    decreases end,
{
    reveal(lf_starts);
    if end > 0 {
        same_lf_offsets_have_same_starts(a, b, end - 1);
        assert((a[end - 1] == 10) == (b[end - 1] == 10));
    }
}

fn masked_line_index_contract(source: &str, spans: &[Range<usize>], byte: usize)
    requires
        valid_utf8(source.spec_bytes()),
        byte <= source.spec_bytes().len(),
        well_formed(spans@),
        separated(spans@, false),
        forall|i: int| 0 <= i < spans@.len() ==>
            (#[trigger] spans@[i]).end <= source.spec_bytes().len() &&
            is_char_boundary(source.spec_bytes(), spans@[i].start as int) &&
            is_char_boundary(source.spec_bytes(), spans@[i].end as int),
{
    let masked = blank_source_words(source, spans);
    let masked = masked.as_str();
    let before = LineIndex::new(source);
    let after = LineIndex::new(masked);
    proof {
        same_lf_offsets_have_same_starts(
            source.spec_bytes(),
            masked.spec_bytes(),
            source.spec_bytes().len() as int,
        );
        assert(before.0@ == after.0@);
    }
    let (row, column) = before.line_col(byte);
    let (masked_row, masked_column) = after.line_col(byte);
    proof {
        if row < masked_row {
            assert(before.0@[masked_row as int] > byte);
            assert(after.0@[masked_row as int] <= byte);
        } else if masked_row < row {
            assert(after.0@[row as int] > byte);
            assert(before.0@[row as int] <= byte);
        }
        assert(row == masked_row);
        assert(column == masked_column);
    }
}
