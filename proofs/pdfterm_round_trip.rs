verus! {
#[verus::trusted]
uninterp spec fn scaled(value: f32, offset: f64, unit: f64) -> f64;
#[verus::trusted]
uninterp spec fn finite64(value: f64) -> bool;
#[verus::trusted]
uninterp spec fn floor64(value: f64) -> int;
#[verus::trusted]
uninterp spec fn integral64(value: f64) -> bool;

#[verus::trusted]
spec fn raw_in_range(value: f64) -> bool {
    &&& finite64(value)
    &&& i32::MIN <= floor64(value)
    &&& (floor64(value) < i32::MAX || (floor64(value) == i32::MAX && integral64(value)))
}

#[verus::trusted]
spec fn truncate_cell(value: f64) -> int {
    floor64(value) + if floor64(value) < 0 && !integral64(value) { 1int } else { 0int }
}

#[verus::trusted]
#[verifier::external_body]
fn scale(value: f32, offset: f64, unit: f64) -> (out: f64)
    ensures finite64(out) == finite64(scaled(value, offset, unit)),
        finite64(out) ==> out == scaled(value, offset, unit),
{ (f64::from(value) - offset) / unit }

#[verus::trusted]
#[verifier::external_body]
fn finite_raw(value: f64) -> (out: bool)
    ensures out == finite64(value),
{ value.is_finite() }

#[verus::trusted]
#[verifier::external_body]
fn below_i32(value: f64) -> (out: bool)
    requires finite64(value),
    ensures out == (floor64(value) < i32::MIN),
{ value < f64::from(i32::MIN) }

#[verus::trusted]
#[verifier::external_body]
fn above_i32(value: f64) -> (out: bool)
    requires finite64(value),
    ensures out == (floor64(value) > i32::MAX || (floor64(value) == i32::MAX && !integral64(value))),
{ value > f64::from(i32::MAX) }

#[verus::trusted]
#[verifier::external_body]
fn raw_integer(value: f64) -> (out: i64)
    requires raw_in_range(value),
    ensures out as int == truncate_cell(value),
{ i64::from(value as i32) }

struct SidecarTransform {
    x_off: f64,
    y_off: f64,
    unit: f64,
}

fn quantized_point(parsed: &SidecarTransform, point: InversePoint) -> (out: Result<(i64,i64), ()>)
    ensures {
        let h = scaled(point.x, parsed.x_off, parsed.unit);
        let v = scaled(point.y_from_top, parsed.y_off, parsed.unit);
        match out {
            Ok((x,y)) => raw_in_range(h) && raw_in_range(v) && x as int == truncate_cell(h) && y as int == truncate_cell(v),
            Err(()) => !raw_in_range(h) || !raw_in_range(v),
        }
    },
{
    /* QUANTIZED_POINT */
}

// Characterize the closed range gate intersected with the truncation cell. In the finite
// in-range model, integral64 distinguishes a closed integer edge from its open interval.
spec fn belongs_to_cell(value: f64, cell: int) -> bool {
    &&& raw_in_range(value)
    &&& if cell > 0 {
        floor64(value) == cell
    } else if cell == 0 {
        floor64(value) == 0 || (floor64(value) == -1 && !integral64(value))
    } else {
        (floor64(value) == cell && integral64(value))
            || (floor64(value) == cell - 1 && !integral64(value))
    }
}

proof fn cell_characterization(value: f64, cell: int)
    ensures belongs_to_cell(value, cell) == (raw_in_range(value) && truncate_cell(value) == cell),
{}

proof fn extreme_cells_are_singletons(value: f64)
    ensures
        belongs_to_cell(value, i32::MIN as int)
            == (finite64(value) && floor64(value) == i32::MIN && integral64(value)),
        belongs_to_cell(value, i32::MAX as int)
            == (finite64(value) && floor64(value) == i32::MAX && integral64(value)),
{}

spec fn representative_in_cell(
    coordinates: SourcePageCoordinates, transform: &SidecarTransform, x: f32, y: f32, raw: Point,
) -> bool {
    let down = float_sub(coordinates.height, y);
    &&& is_finite(x) && is_finite(y) && is_finite(down)
    &&& belongs_to_cell(scaled(x, transform.x_off, transform.unit), raw.h as int)
    &&& belongs_to_cell(scaled(down, transform.y_off, transform.unit), raw.v as int)
}

type ClickReply = ((i32, i32), Option<(f32, f32)>);

fn observed_click(reply: ClickReply, x: i32, y: i32) -> (out: Result<(f32, f32), ()>)
    requires reply.0 == (x, y),
    ensures out == match reply.1 { Some(p) => Ok(p), None => Err(()) },
{
    match reply.1 { Some(p) => Ok(p), None => Err(()) }
}

// One observation from the revision-checked page at its actual frame config.
fn worker_synctex_point(coordinates: SourcePageCoordinates, page: u32, x: u32, y: u32, reply: ClickReply)
    -> (out: Result<InversePoint, ()>)
    requires page <= i32::MAX as u32, reply.0 == (x as i32, y as i32),
    ensures match reply.1 {
        None => out.is_err(),
        Some((px, py)) => {
            let down = float_sub(coordinates.height, py);
            if is_finite(px) && is_finite(py) && is_finite(down) {
                out.is_ok() && out.unwrap().page == page + 1 && out.unwrap().x == px
                    && out.unwrap().y_from_top == down && out.unwrap().page_height_pt == coordinates.height
            } else { out.is_err() }
        },
    },
{
    /* WORKER_POINT */
}

spec fn observed_in_cell(
    coordinates: SourcePageCoordinates, transform: &SidecarTransform, reply: ClickReply, raw: Point,
) -> bool {
    match reply.1 {
        Some((x, y)) => representative_in_cell(coordinates, transform, x, y, raw),
        None => false,
    }
}

fn anchors_at_device_point<A: Copy>(
    coordinates: SourcePageCoordinates, transform: &SidecarTransform, page: u32,
    x: u32, y: u32, reply: ClickReply, records: &[DirectRecord<A>],
) -> (out: Result<Vec<A>, ()>)
    requires page <= i32::MAX as u32, reply.0 == (x as i32, y as i32),
    ensures
        reply.1.is_none() ==> out.is_err(),
        forall|raw: Point| #[trigger] observed_in_cell(coordinates, transform, reply, raw) ==>
            out.is_ok() && out.unwrap()@ == direct_indices(records@, raw, records.len() as int)
                .map_values(|j: usize| records@[j as int].anchor),
{
    let point = worker_synctex_point(coordinates, page, x, y, reply)?;
    let (h, v) = quantized_point(transform, point)?;
    let raw = Point { h, v };
    let anchors = direct_anchors(records, raw);
    proof {
        assert forall|expected: Point| #[trigger] observed_in_cell(coordinates, transform, reply, expected)
            implies raw == expected by {
            cell_characterization(scaled(point.x, transform.x_off, transform.unit), expected.h as int);
            cell_characterization(scaled(point.y_from_top, transform.y_off, transform.unit), expected.v as int);
        }
    }
    Ok(anchors)
}

proof fn witnessed_index<A>(records: Seq<DirectRecord<A>>, raw: Point, end: int, witness: int)
    requires 0 <= witness < end <= records.len() <= usize::MAX,
        supports(records[witness], raw),
    ensures direct_indices(records, raw, end).contains(witness as usize),
    decreases end,
{
    if witness < end - 1 {
        witnessed_index(records, raw, end - 1, witness);
    }
    if supports(records[end - 1], raw) {
        pushed_member(direct_indices(records, raw, end - 1), (end - 1) as usize, witness as usize);
    }
}

proof fn unique_index<A>(records: Seq<DirectRecord<A>>, raw: Point, end: int, witness: int)
    requires 0 <= end <= records.len() <= usize::MAX,
        0 <= witness < records.len(),
        forall|j: int| 0 <= j < end ==> (#[trigger] supports(records[j], raw) == (j == witness)),
    ensures direct_indices(records, raw, end) =~= if witness < end { seq![witness as usize] } else { Seq::empty() },
    decreases end,
{
    if end > 0 {
        unique_index(records, raw, end - 1, witness);
        assert(supports(records[end - 1], raw) == (end - 1 == witness));
    }
}

// The source-to-PDF leg supplies its independently attested occurrence as `expected` and a
// representative from the same page/config/snapshot. The checked return leg recovers that
// occurrence, not a pixel. This theorem never assumes that the query already returned it.
fn recover_attested_occurrence<A: Copy>(
    coordinates: SourcePageCoordinates, transform: &SidecarTransform, page: u32,
    x: u32, y: u32, reply: ClickReply, records: &[DirectRecord<A>],
    Ghost(raw): Ghost<Point>, Ghost(witness): Ghost<int>, Ghost(expected): Ghost<A>,
) -> (out: Result<Vec<A>, ()>)
    requires page <= i32::MAX as u32, reply.0 == (x as i32, y as i32),
        observed_in_cell(coordinates, transform, reply, raw),
        0 <= witness < records.len(),
        records@[witness].anchor == expected,
        supports(records@[witness], raw),
    ensures out.is_ok() && out.unwrap()@.contains(expected),
        (forall|j: int| 0 <= j < records.len() ==> (#[trigger] supports(records@[j], raw) == (j == witness))) ==>
            out.unwrap()@ == seq![expected],
{
    let out = anchors_at_device_point(coordinates, transform, page, x, y, reply, records);
    proof {
        let indices = direct_indices(records@, raw, records.len() as int);
        assert(out.is_ok());
        witnessed_index(records@, raw, records.len() as int, witness);
        let j = choose|j: int| 0 <= j < indices.len() && #[trigger] indices[j] == witness as usize;
        assert(out.unwrap()@[j] == expected);
        if forall|k: int| 0 <= k < records.len() ==> (#[trigger] supports(records@[k], raw) == (k == witness)) {
            unique_index(records@, raw, records.len() as int, witness);
            assert(indices == seq![witness as usize]);
            assert(out.unwrap()@ =~= seq![expected]);
        }
    }
    out
}

// A bounding rectangle spanning two owners can include a cell supported by neither.
fn gap_example() -> (out: Vec<u32>)
    ensures out@ == Seq::<u32>::empty(),
{
    let records = [
        DirectRecord { anchor: 11u32, extent: [0, 1, 0, 2], marker: Point { h: 1, v: 1 } },
        DirectRecord { anchor: 22u32, extent: [3, 4, 0, 2], marker: Point { h: 3, v: 1 } },
    ];
    let query = Point { h: 2, v: 1 };
    let out = direct_anchors(&records, query);
    proof { reveal_with_fuel(direct_indices, 3); }
    out
}

// Two independently attested occurrence identities can share one raw cell.
fn overlapping_example() -> (out: Vec<u32>)
    ensures out@ == seq![11u32,22u32],
{
    let query = Point { h: 2, v: 1 };
    let records = [
        DirectRecord { anchor: 11u32, extent: [0, 3, 0, 2], marker: query },
        DirectRecord { anchor: 22u32, extent: [1, 4, 0, 2], marker: query },
    ];
    let out = direct_anchors(&records, query);
    proof { reveal_with_fuel(direct_indices, 3); }
    out
}

}
