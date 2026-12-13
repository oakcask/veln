binding_type(record([x-int]),[],record([x-int])).
binding_type(adt(builtin,'Option',[record([a-int])]),[payload('Some',only),field(a)],int).
binding_type(singleton(adt(builtin,'Result',[int,string]),'Err'),[payload('Err',only)],string).
binding_type(adt(builtin,'List',[int]),[payload('Cons',head)],int).
binding_type(adt(builtin,'List',[int]),[payload('Cons',tail)],adt(builtin,'List',[int])).
source_payloads(adt(owner(resolved,c),c,[int,string]),more,descriptor(c,more,rigid(ref(builtin,s),s),[rigid(ref(builtin,a),a),rigid(ref(builtin,b),b)],[rigid(ref(builtin,b),b),adt(builtin,'Vec',[rigid(ref(builtin,a),a)]),rigid(ref(builtin,s),s)]),[string,adt(builtin,'Vec',[int]),adt(owner(resolved,c),c,[int,string])]).
source_payloads(singleton(adt(owner(resolved,c),c,[]),more),more,descriptor(c,more,rigid(ref(builtin,s),s),[],[int]),[int]).
source_payloads(finite_set(adt(owner(resolved,c),c,[]),[less,more]),more,descriptor(c,more,rigid(ref(builtin,s),s),[],[int]),[int]).
