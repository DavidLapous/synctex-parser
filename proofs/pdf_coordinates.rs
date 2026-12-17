use vstd::prelude::*;
verus! {
#[verus::trusted]
uninterp spec fn is_finite(x: f32) -> bool;
#[verus::trusted]
uninterp spec fn float_sub(x: f32, y: f32) -> f32;
#[verus::trusted]
#[verifier::external_body]
fn finite(x: f32) -> (r: bool) ensures r == is_finite(x), { x.is_finite() }
#[verus::trusted]
#[verifier::external_body]
fn subtract(x: f32, y: f32) -> (r: f32)
    ensures
        is_finite(r) == is_finite(float_sub(x, y)),
        is_finite(r) ==> r == float_sub(x, y),
{ x - y }

/* TYPES */
impl SourcePageCoordinates {
    fn flip_y(self, y: f32) -> (r: Result<f32, ()>)
        ensures r == if is_finite(y) && is_finite(float_sub(self.height, y)) {
            Ok(float_sub(self.height, y))
        } else { Err(()) },
    {
        /* FLIP */
    }

    fn pdf_point(self, x: f32, y_from_top: f32) -> (r: Result<(f32, f32), ()>)
        ensures r == if is_finite(x) && is_finite(y_from_top) && is_finite(float_sub(self.height, y_from_top)) {
            Ok((x, float_sub(self.height, y_from_top)))
        } else { Err(()) },
    {
        /* PDF_POINT */
    }

    fn inverse_point(
        self,
        page: u32,
        pdf_x: f32,
        pdf_y: f32,
    ) -> (r: Result<InversePoint, ()>)
        ensures match r {
            Ok(p) => is_finite(pdf_x) && is_finite(pdf_y) && is_finite(float_sub(self.height, pdf_y))
                && p.page == page && p.x == pdf_x && p.y_from_top == float_sub(self.height, pdf_y)
                && p.page_height_pt == self.height,
            Err(()) => !is_finite(pdf_x) || !is_finite(pdf_y) || !is_finite(float_sub(self.height, pdf_y)),
        },
    {
        /* INVERSE_POINT */
    }
}
}
