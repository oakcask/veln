synth(declared(1,fn([],none,int,row([],[]))),reference(2),fn([],none,int,row([],[])),row([],[])).
synth(declared(1,fn([],none,int,row([ref(builtin,net)],[]))),reference(1),fn([],none,int,row([],[])),row([ref(builtin,net)],[])).
check(scheme(2,rigid(ref(builtin,id),t),[rigid(ref(builtin,id),t)],rigid(ref(builtin,id),t),row([],[])),reference(2,int),fn([bool],none,int,row([],[])),row([],[])).
check(scheme(3,[rigid(ref(builtin,pick),a),rigid(ref(builtin,pick),b)],[rigid(ref(builtin,pick),b),rigid(ref(builtin,pick),a)],rigid(ref(builtin,pick),b),row([],[])),reference(3,[int,bool]),fn([int,bool],none,int,row([],[])),row([],[])).
synth(declared(4,fn([bool],some(int),bool,row([],[]))),reference(4),fn([bool],some(adt(builtin,'List',[int])),bool,row([],[])),row([],[])).
