instantiate([rigid(ref(builtin,f),a),rigid(ref(builtin,f),b)],[rigid(ref(builtin,f),b),int],adt(builtin,'Result',[rigid(ref(builtin,f),b),adt(builtin,'Option',[rigid(ref(builtin,f),a)])]),adt(builtin,'Result',[int,adt(builtin,'Option',[int])])).
instantiate([rigid(ref(builtin,f),a),rigid(ref(builtin,f),b)],[bool,int],
    fn([rigid(ref(builtin,f),b)],none,rigid(ref(builtin,f),a),row([ref(builtin,stdio)],[])),
    fn([int],none,bool,row([],[]))).
instantiate([rigid(ref(builtin,f),a),rigid(ref(builtin,f),b)],[bool,int],
    record([x-rigid(ref(builtin,f),b),y-rigid(ref(builtin,f),a)]),record([x-bool,y-int])).
instantiate([rigid(ref(builtin,f),a)],[int],record([x-rigid(ref(builtin,f),a)]),record([y-int])).
instantiate([rigid(ref(builtin,f),a)],[int],record([x-rigid(ref(builtin,f),a)]),record([])).
