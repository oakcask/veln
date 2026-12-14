inferred_constructor(builtin('Some'),[int],singleton(adt(builtin,'Option',[int]),'Some')).
inferred_constructor(source(pair,build,[rigid(ref(builtin,pair),a),rigid(ref(builtin,pair),b)],
    [rigid(ref(builtin,pair),b),rigid(ref(builtin,pair),a)]),
    [string,int],singleton(adt(owner(resolved,pair),pair,[int,string]),build)).
target(selected_variant(build),name([package,alias,build]),none,none,[]).
projected_some(adt(builtin,'Option',[adt(owner(resolved,state),state,[])]),
    singleton(adt(owner(resolved,state),state,[]),ready),singleton(adt(builtin,'Option',[singleton(adt(owner(resolved,state),state,[]),ready)]),'Some')).
