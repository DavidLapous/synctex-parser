// Last declaration, including a blank spelling. Positions are in declaration order.
spec fn newest(tags:Seq<u32>, stop:int, table:Map<u32,usize>) -> bool {
    &&& forall|i:int| 0 <= i < stop ==> table.contains_key(#[trigger] tags[i]) && i <= table[tags[i]]
    &&& forall|t:u32| table.contains_key(t) ==> #[trigger] table[t] < stop && tags[table[t] as int] == t
}

fn latest_decl(tags:&[u32]) -> (out:HashMap<u32,usize>)
    ensures hash_map_wf(&out), newest(tags@,tags@.len() as int,out@),
{
    let mut latest = HashMap::new();
    let mut input = 0usize;
    while input < tags.len()
        invariant input <= tags.len(), hash_map_wf(&latest), newest(tags@,input as int,latest@),
        decreases tags.len()-input,
    {
        let tag = &tags[input];
        let ghost prev = latest@;
        /* LAST */
        assert forall|t:u32| latest@.contains_key(t) implies
            #[trigger] latest@[t] < input+1 && tags@[latest@[t] as int] == t by {
            if t != *tag { assert(prev.contains_key(t)); assert(latest@[t] == prev[t]); }
        }
        assert forall|i:int| 0 <= i < input+1 implies
            latest@.contains_key(#[trigger] tags@[i]) && i <= latest@[tags@[i]] by {
            if i < input { assert(prev.contains_key(tags@[i])); }
        }
        input += 1;
    }
    latest
}

fn accepted_input(tags:&[u32], blank:&[bool], latest:&HashMap<u32,usize>, tag:u32) -> (out:Option<usize>)
    requires tags.len() == blank.len(), hash_map_wf(latest), newest(tags@,tags@.len() as int,latest@),
    ensures
        out == if !latest@.contains_key(tag) || blank@[latest@[tag] as int] {
            None
        } else { Some(latest@[tag]) },
        forall|i:usize| out == Some(i) ==> i < tags.len() && tags@[i as int] == tag && !blank@[i as int]
            && (forall|j:int| i < j < tags.len() ==> #[trigger] tags@[j] != tag),
{
    /* LOOKUP */
    Some(input)
}

// Iterator filter/map lowered to a loop over the very same records. The
// specification is the old materialized collector, with multiplicity and order.
fn streamed<A: Copy>(records: &[DirectRecord<A>], point: Point) -> (anchors:Vec<A>)
    ensures anchors@ == direct_indices(records@, point, records@.len() as int)
        .map_values(|index: usize| records@[index as int].anchor),
{
    let mut anchors = Vec::new();
    let mut i = 0;
    while i < records.len()
        invariant i <= records.len(), anchors@ == direct_indices(records@,point,i as int)
            .map_values(|id:usize| records@[id as int].anchor),
        decreases records.len()-i,
    {
        let record = &records[i];
        let ghost old = anchors@;
        let ghost ids = direct_indices(records@,point,i as int);
        /* KEEP */
        proof {
            let new = direct_indices(records@,point,i+1);
            if supports(*record,point) {
                assert(new == ids.push(i));
                assert(anchors@ == old.push(record.anchor));
                assert forall|k:int| 0 <= k < new.len() implies
                    #[trigger] anchors@[k] == records@[new[k] as int].anchor by {
                    if k < ids.len() { assert(old[k] == records@[ids[k] as int].anchor); }
                }
            } else { assert(new == ids); }
            assert(anchors@ =~= new.map_values(|id:usize| records@[id as int].anchor));
        }
        i += 1;
    }
    anchors
}
