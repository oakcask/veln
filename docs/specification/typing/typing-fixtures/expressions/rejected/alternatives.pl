check([],conditional([bool],[singleton(adt(builtin,'Option',[int]),'Some')],singleton(adt(builtin,'Option',[int]),'None')),singleton(adt(builtin,'Option',[int]),'Some'),row([],[])).
check([],arms([singleton(adt(owner(p,m),state,[]),a),singleton(adt(owner(p,m),state,[]),c)]),finite_set(adt(owner(p,m),state,[]),[a,b]),row([],[])).
check([],arms([singleton(adt(owner(p,m),state,[]),a),singleton(adt(owner(q,m),state,[]),a)]),adt(owner(p,m),state,[]),row([],[])).
