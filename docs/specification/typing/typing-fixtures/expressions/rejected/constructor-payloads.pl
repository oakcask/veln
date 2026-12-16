check(base(adt(builtin,'Option',[record([x-int,y-bool])])),construct('Some',[record([x-int])]),adt(builtin,'Option',[record([x-int,y-bool])]),row([],[])).
check(base(adt(builtin,'Option',[singleton(adt(owner(p,m),state,[]),ready)])),construct('Some',[adt(owner(p,m),state,[])]),adt(builtin,'Option',[singleton(adt(owner(p,m),state,[]),ready)]),row([],[])).
synth(list_tail(adt(builtin,'List',[adt(owner(p,m),state,[])])),construct('Cons',[singleton(adt(owner(p,m),state,[]),ready),adt(builtin,'List',[singleton(adt(owner(p,m),state,[]),closed)])]),singleton(adt(builtin,'List',[singleton(adt(owner(p,m),state,[]),ready)]),'Cons'),row([],[])).
synth(source(adt(owner(resolved,c),c,[int]),descriptor(c,empty,rigid(ref(builtin,s),s),[rigid(ref(builtin,a),a)],[])),construct(empty,[]),singleton(adt(owner(resolved,c),c,[bool]),empty),row([],[])).
check(source(adt(owner(resolved,c),c,[]),descriptor(c,more,rigid(ref(builtin,s),s),[],[record([x-int,y-bool])])),construct(more,[record([x-int])]),adt(owner(resolved,c),c,[]),row([],[])).
synth(list_tail(adt(builtin,'List',[adt(owner(p,m),state,[])])),construct('Cons',[singleton(adt(owner(p,m),state,[]),ready),adt(builtin,'List',[singleton(adt(owner(p,m),state,[]),ready)])]),singleton(adt(builtin,'List',[singleton(adt(owner(p,m),state,[]),ready)]),'Cons'),row([],[])).
synth(base(adt(builtin,'Option',[adt(owner(p,m),state,[])])),construct('Some',[adt(owner(p,m),state,[])]),singleton(adt(builtin,'Option',[singleton(adt(owner(p,m),state,[]),ready)]),'Some'),row([],[])).
% A narrower tail hint is not valid for the same base-typed tail.
synth(list_tail(adt(builtin,'List',[adt(owner(p,m),state,[])])),construct('Cons',[singleton(adt(owner(p,m),state,[]),ready),adt(builtin,'List',[adt(owner(p,m),state,[])])]),singleton(adt(builtin,'List',[adt(owner(p,m),state,[])]),'Cons'),row([],[])).
contextual_constructor(adt(builtin,'List',[int]),'Cons',[int,adt(builtin,'List',[string])],singleton(adt(builtin,'List',[int]),'Cons')).
