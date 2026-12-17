use vstd::prelude::*;
verus! {
/* TYPES */

#[verus::trusted]
uninterp spec fn finite_value(value: f32) -> bool;

// A numeric ordering key, which can identify the two representations of zero.
#[verus::trusted]
uninterp spec fn coord(value: f32) -> int;

#[verus::trusted]
uninterp spec fn pos_inf() -> f32;

#[verus::trusted]
uninterp spec fn neg_inf() -> f32;

#[verus::trusted]
#[verifier::external_body]
fn initial_low() -> (out: f32)
    ensures out == pos_inf(),
{ f32::INFINITY }

#[verus::trusted]
#[verifier::external_body]
fn initial_high() -> (out: f32)
    ensures out == neg_inf(),
{ f32::NEG_INFINITY }

#[verus::trusted]
spec fn finite_coord(value: f32) -> bool {
    finite_value(value) && value != pos_inf() && value != neg_inf()
}

#[verus::trusted]
#[verifier::external_body]
fn finite(value: f32) -> (out: bool)
    ensures out == finite_coord(value),
{ value.is_finite() }

#[verus::trusted]
#[verifier::external_body]
fn lower(a: f32, b: f32) -> (out: f32)
    requires (a == pos_inf() || finite_coord(a)), finite_coord(b),
    ensures finite_coord(out),
        coord(out) == if a == pos_inf() || coord(b) < coord(a) { coord(b) } else { coord(a) },
{ a.min(b) }

#[verus::trusted]
#[verifier::external_body]
fn higher(a: f32, b: f32) -> (out: f32)
    requires (a == neg_inf() || finite_coord(a)), finite_coord(b),
    ensures finite_coord(out),
        coord(out) == if a == neg_inf() || coord(b) > coord(a) { coord(b) } else { coord(a) },
{ a.max(b) }

type Device = (i32, i32);
type Paper = (f32, f32);
type DeviceReply = (Paper, Option<Device>);
type PaperReply = (Device, Option<Paper>);

spec fn rect_finite(rect: SearchRect) -> bool {
    finite_coord(rect.left) && finite_coord(rect.right) && finite_coord(rect.top) && finite_coord(rect.bottom)
}

spec fn page_corner(rect: SearchRect, i: int) -> Paper {
    if i == 0 { (rect.left, rect.top) }
    else if i == 1 { (rect.right, rect.top) }
    else if i == 2 { (rect.left, rect.bottom) }
    else { (rect.right, rect.bottom) }
}

spec fn device_corners(cell: PixelRect) -> Seq<Device> {
    seq![(cell.left as i32, cell.top as i32), (cell.right as i32, cell.top as i32),
         (cell.left as i32, cell.bottom as i32), (cell.right as i32, cell.bottom as i32)]
}

// Replies model observations of PDFium at the listed arguments with one fixed page and frame config.
// There is no asserted relation between the observations in the two directions.
fn observed_device(reply: DeviceReply, argument: Paper) -> (out: Option<Device>)
    requires argument == reply.0,
    ensures out == reply.1,
{ reply.1 }

fn observed_paper(reply: PaperReply, argument: Device) -> (out: Option<Paper>)
    requires argument == reply.0,
    ensures out == reply.1,
{ reply.1 }

spec fn extrema(points: Seq<(int, int)>, n: int, l: int, r: int, t: int, b: int) -> bool {
    &&& forall|j: int| 0 <= j < n ==> {
        let p = #[trigger] points[j];
        l <= p.0 <= r && t <= p.1 <= b
    }
    &&& n > 0 ==> {
        &&& exists|j: int| 0 <= j < n && (#[trigger] points[j]).0 == l
        &&& exists|j: int| 0 <= j < n && (#[trigger] points[j]).0 == r
        &&& exists|j: int| 0 <= j < n && (#[trigger] points[j]).1 == t
        &&& exists|j: int| 0 <= j < n && (#[trigger] points[j]).1 == b
    }
}

spec fn min_int(a: int, b: int) -> int { if a < b { a } else { b } }
spec fn max_int(a: int, b: int) -> int { if a > b { a } else { b } }

proof fn add_extrema(points: Seq<(int, int)>, n: int, l: int, r: int, t: int, b: int)
    requires 0 <= n < points.len(), extrema(points, n, l, r, t, b),
    ensures extrema(points, n + 1,
        if n == 0 { points[n].0 } else { min_int(l, points[n].0) },
        if n == 0 { points[n].0 } else { max_int(r, points[n].0) },
        if n == 0 { points[n].1 } else { min_int(t, points[n].1) },
        if n == 0 { points[n].1 } else { max_int(b, points[n].1) }),
{
    let p = points[n];
    if n > 0 {
        assert forall|j: int| 0 <= j < n + 1 implies {
            let q = #[trigger] points[j];
            min_int(l,p.0) <= q.0 <= max_int(r,p.0) && min_int(t,p.1) <= q.1 <= max_int(b,p.1)
        } by { if j < n { assert(l <= points[j].0 <= r && t <= points[j].1 <= b); } }
        if l <= p.0 { let j = choose|j: int| 0 <= j < n && (#[trigger] points[j]).0 == l; }
        if r >= p.0 { let j = choose|j: int| 0 <= j < n && (#[trigger] points[j]).0 == r; }
        if t <= p.1 { let j = choose|j: int| 0 <= j < n && (#[trigger] points[j]).1 == t; }
        if b >= p.1 { let j = choose|j: int| 0 <= j < n && (#[trigger] points[j]).1 == b; }
    }
}

spec fn pixel_numbers(trace: Seq<DeviceReply>) -> Seq<(int, int)> {
    trace.map_values(|reply: DeviceReply| {
        let p = reply.1.unwrap();
        (p.0 as int, p.1 as int)
    })
}

spec fn paper_numbers(trace: Seq<PaperReply>) -> Seq<(int, int)> {
    trace.map_values(|reply: PaperReply| {
        let p = reply.1.unwrap();
        (coord(p.0), coord(p.1))
    })
}

fn page_rect_pixel_bounds(bounds: SearchRect, trace: &[DeviceReply; 4]) -> (out: Option<(i32, i32, i32, i32)>)
    requires forall|j:int| 0 <= j < 4 ==> (#[trigger] trace@[j]).0 == page_corner(bounds, j),
    ensures match out {
        Some((l,r,t,b)) => rect_finite(bounds)
            && (forall|j:int| 0 <= j < 4 ==> (#[trigger] trace@[j]).1.is_some())
            && extrema(pixel_numbers(trace@), 4, l as int, r as int, t as int, b as int),
        None => !rect_finite(bounds)
            || (exists|j:int| 0 <= j < 4 && (#[trigger] trace@[j]).1.is_none()),
    },
{
    /* FORWARD_START */
    /* FORWARD_STEPS */
    /* FORWARD_END */
}

fn page_cell_bounds(cell: PixelRect, trace: &[PaperReply;4]) -> (out: Option<(f32, f32, f32, f32)>)
    requires
        forall|j:int| 0 <= j < 4 ==> (#[trigger] trace@[j]).0 == device_corners(cell)[j],
        forall|j:int| 0 <= j < 4 && (#[trigger] trace@[j]).1.is_some() ==>
            finite_coord(trace@[j].1.unwrap().0) && finite_coord(trace@[j].1.unwrap().1),
    ensures match out {
        Some((b,l,t,r)) => (forall|j:int| 0 <= j < 4 ==> (#[trigger] trace@[j]).1.is_some())
            && finite_coord(l) && finite_coord(r) && finite_coord(t) && finite_coord(b)
            && extrema(paper_numbers(trace@), 4, coord(l), coord(r), coord(b), coord(t)),
        None => exists|j:int| 0 <= j < 4 && (#[trigger] trace@[j]).1.is_none(),
    },
{
    /* INVERSE_START */
    let mut i = 0;
    while i < 4
        invariant
            i <= 4,
            corners@.map_values(|p:(u32,u32)| (p.0 as i32,p.1 as i32)) == device_corners(cell),
            forall|j:int| 0 <= j < 4 ==> (#[trigger] trace@[j]).0 == device_corners(cell)[j],
            forall|j:int| 0 <= j < 4 && (#[trigger] trace@[j]).1.is_some() ==>
                finite_coord(trace@[j].1.unwrap().0) && finite_coord(trace@[j].1.unwrap().1),
            forall|j:int| 0 <= j < i ==> (#[trigger] trace@[j]).1.is_some(),
            i == 0 ==> left == pos_inf() && right == neg_inf()
                && bottom == pos_inf() && top == neg_inf(),
            i > 0 ==> finite_coord(left) && finite_coord(right) && finite_coord(top) && finite_coord(bottom),
            extrema(paper_numbers(trace@), i as int, coord(left), coord(right), coord(bottom), coord(top)),
        decreases 4 - i,
    {
        let (x,y) = corners[i];
        let ghost prior = (coord(left), coord(right), coord(bottom), coord(top));
        /* INVERSE_STEP */
        proof {
            let all = paper_numbers(trace@);
            assert(all[i as int] == (coord(x),coord(y)));
            add_extrema(all, i as int, prior.0, prior.1, prior.2, prior.3);
        }
        i += 1;
    }
    /* INVERSE_END */
}
}
