instantiate([rigid(ref(builtin,f),a),rigid(ref(builtin,f),b)],[rigid(ref(builtin,f),b),int],adt(builtin,'Result',[rigid(ref(builtin,f),b),adt(builtin,'Option',[rigid(ref(builtin,f),a)])]),adt(builtin,'Result',[int,adt(builtin,'Option',[rigid(ref(builtin,f),b)])])).
instantiate([rigid(ref(builtin,f),a),rigid(ref(builtin,f),b)],[bool,int],
    fn([rigid(ref(builtin,f),b)],none,rigid(ref(builtin,f),a),row([ref(builtin,stdio)],[])),
    fn([int],none,bool,row([ref(builtin,stdio)],[]))).
