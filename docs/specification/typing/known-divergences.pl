% divergence(Input, Model, Compiler, Class, Reason, TrackingPullRequest).
divergence(meet(adt(owner(demo,states),'Ignored',[adt(owner(demo,states),'State',[])]),
                adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Ready')])),
           none,some(adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Ready')])),compiler,
           'Meet selection skipped exact admission for an irrelevant parameter',
           'https://github.com/oakcask/veln/pull/2314').
divergence(meet(adt(owner(demo,states),'Ignored',[adt(owner(demo,states),'State',[])]),
                adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Closed')])),
           none,some(adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Closed')])),compiler,
           'Meet selection skipped exact admission for an irrelevant parameter',
           'https://github.com/oakcask/veln/pull/2314').
divergence(meet(adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Ready')]),
                adt(owner(demo,states),'Ignored',[adt(owner(demo,states),'State',[])])),
           none,some(adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Ready')])),compiler,
           'Meet selection skipped exact admission for an irrelevant parameter',
           'https://github.com/oakcask/veln/pull/2314').
divergence(meet(adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Ready')]),
                adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Closed')])),
           none,some(adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Closed')])),compiler,
           'Meet selection skipped exact admission for an irrelevant parameter',
           'https://github.com/oakcask/veln/pull/2314').
divergence(meet(adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Closed')]),
                adt(owner(demo,states),'Ignored',[adt(owner(demo,states),'State',[])])),
           none,some(adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Closed')])),compiler,
           'Meet selection skipped exact admission for an irrelevant parameter',
           'https://github.com/oakcask/veln/pull/2314').
divergence(meet(adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Closed')]),
                adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Ready')])),
           none,some(adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Closed')])),compiler,
           'Meet selection skipped exact admission for an irrelevant parameter',
           'https://github.com/oakcask/veln/pull/2314').
