aggregate_context(vec,[blocked],[],none).
aggregate_context(vec,[blocked],[[evidence([],string,accepted)]],adt(builtin,'Vec',[string])).
aggregate_context(dict,[blocked,evidence([],int,accepted)],[],none).
aggregate_context(dict,[evidence([],int,accepted),blocked],
    [[evidence([],int,accepted),evidence([],string,accepted)]],adt(builtin,'Dict',[int,string])).
aggregate_context(some,[blocked],[[evidence([],string,accepted)]],singleton(adt(builtin,'Option',[string]),'Some')).
aggregate_context(variant(pair,pair),[blocked,evidence([],int,accepted)],
    [[evidence([],string,accepted),evidence([],int,accepted)]],singleton(adt(owner(resolved,pair),pair,[string,int]),pair)).
