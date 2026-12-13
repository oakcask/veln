instantiate([rigid(ref(builtin,f),a),rigid(ref(builtin,f),b)],[rigid(ref(builtin,f),b),int],adt(builtin,'Result',[rigid(ref(builtin,f),b),adt(builtin,'Option',[rigid(ref(builtin,f),a)])]),adt(builtin,'Result',[int,adt(builtin,'Option',[rigid(ref(builtin,f),b)])])).
instantiate([rigid(ref(builtin,f),a),rigid(ref(builtin,f),b)],[bool,int],
    fn([rigid(ref(builtin,f),b)],none,rigid(ref(builtin,f),a),row([ref(builtin,stdio)],[])),
    fn([int],none,bool,row([ref(builtin,stdio)],[]))).
instantiate([rigid(ref(builtin,f),a),rigid(ref(builtin,f),b)],[bool,int],
    record([x-rigid(ref(builtin,f),b),y-record([p-rigid(ref(builtin,f),a),q-rigid(ref(builtin,f),b)])]),
    record([x-int,y-record([p-bool,q-int])])).
instantiate([rigid(ref(builtin,f),a)],[string],record([]),record([])).
