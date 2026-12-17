use vstd::prelude::*;
verus! {
type Link = (u32, i64, i64);

fn data_tag(keys: &[Link], i: usize) -> (r: u32)
    requires i < keys.len(), ensures r == keys@[i as int].0,
{ keys[i].0 }

fn data_line(keys: &[Link], i: usize) -> (r: i64)
    requires i < keys.len(), ensures r == keys@[i as int].1,
{ keys[i].1 }

fn data_col(keys: &[Link], i: usize) -> (r: i64)
    requires i < keys.len(), ensures r == keys@[i as int].2,
{ keys[i].2 }

fn pair_candidates(keys: &[Link], nds_l: Option<(usize, i64)>, nds_r: Option<(usize, i64)>, container: Option<usize>)
    -> (out: Vec<usize>)
    requires
        nds_l matches Some((l, _)) ==> l < keys.len(),
        nds_r matches Some((r, _)) ==> r < keys.len(),
        container matches Some(c) ==> c < keys.len(),
    ensures
        match (nds_l, nds_r, container) {
            (Some((l, dl)), Some((r, dr)), _) => {
                let lk = keys@[l as int];
                let rk = keys@[r as int];
                if lk == rk {
                    out@ == seq![if dl > dr { r } else { l }]
                } else if rk.1 < lk.1 || (rk.1 == lk.1 && dl > dr) {
                    out@ == seq![r, l]
                } else {
                    out@ == seq![l, r]
                }
            },
            (Some((l, _)), None, _) => out@ == seq![l],
            (None, Some((r, _)), _) => out@ == seq![r],
            (None, None, Some(c)) => out@ == seq![c],
            (None, None, None) => out@ == Seq::<usize>::empty(),
        },
        forall|j: int| 0 <= j < out@.len() ==> #[trigger] out@[j] < keys.len(),
        out@.len() <= 2,
{
    /* PAIR */
}

fn singleton_vec(value: Option<usize>) -> (out: Vec<usize>)
    ensures out@ == match value { Some(v) => seq![v], None => Seq::<usize>::empty() },
{
    match value { Some(v) => vec![v], None => vec![] }
}

fn closer_or_earlier(keys: &[Link], cur: Option<(usize, i64)>, d: i64, ch: usize) -> (out: bool)
    requires d > 0, ch < keys.len(), cur matches Some((i, _)) ==> i < keys.len(),
    ensures cur matches Some((_, 0)) ==> !out,
{
    /* CLOSER */
}

fn terminal_hbox_scan(keys: &[Link], children: &[usize], gaps: &[i64], marker: usize)
    -> (out: (Option<(usize, i64)>, Option<(usize, i64)>))
    requires
        keys.len() == gaps.len(),
        marker < children.len(),
        forall|i: int| 0 <= i < children.len() ==> #[trigger] children@[i] < gaps.len(),
        forall|i: int| 0 <= i < children.len() ==> #[trigger] gaps@[children@[i] as int] > i64::MIN,
        forall|i: int| 0 <= i < children.len() ==> (#[trigger] gaps@[children@[i] as int] == 0 <==> i == marker),
    ensures out.0 == Some((children@[marker as int], 0)),
        out.1 matches Some((r, d)) ==> r < keys.len() && d > 0,
{
    let mut i = 0;
    let mut l = None::<(usize, i64)>;
    let mut r = None::<(usize, i64)>;
    while i < children.len()
        invariant
            i <= children.len(),
            keys.len() == gaps.len(),
            marker < children.len(),
            forall|j: int| 0 <= j < children.len() ==> #[trigger] children@[j] < gaps.len(),
            forall|j: int| 0 <= j < children.len() ==> #[trigger] gaps@[children@[j] as int] > i64::MIN,
            forall|j: int| 0 <= j < children.len() ==> (#[trigger] gaps@[children@[j] as int] == 0 <==> j == marker),
            l matches Some((li, ld)) ==> li < keys.len() && ld >= 0,
            r matches Some((ri, rd)) ==> ri < keys.len() && rd > 0,
            marker < i ==> l == Some((children@[marker as int], 0)),
        decreases children.len() - i,
    {
        let ch = children[i];
        proof {
            assert(children@[i as int] < gaps.len());
            assert(ch < gaps.len());
        }
        /* SIDE_SCAN */
        i += 1;
    }
    (l, r)
}

fn terminal_hbox_pair(keys: &[Link], children: &[usize], gaps: &[i64], marker: usize) -> (out: Vec<usize>)
    requires
        keys.len() == gaps.len(),
        marker < children.len(),
        forall|i: int| 0 <= i < children.len() ==> #[trigger] children@[i] < gaps.len(),
        forall|i: int| 0 <= i < children.len() ==> #[trigger] gaps@[children@[i] as int] > i64::MIN,
        forall|i: int| 0 <= i < children.len() ==> (#[trigger] gaps@[children@[i] as int] == 0 <==> i == marker),
    ensures out@.contains(children@[marker as int]),
{
    let (left, right) = terminal_hbox_scan(keys, children, gaps, marker);
    let out = pair_candidates(keys, left, right, None);
    proof {
        let l = children@[marker as int];
        match right {
            Some((r, _)) => {
                if keys@[l as int] != keys@[r as int] && keys@[r as int].1 < keys@[l as int].1 {
                    assert(out@[1] == l);
                } else {
                    assert(out@[0] == l);
                }
            },
            None => { assert(out@[0] == l); },
        }
    }
    out
}

}
