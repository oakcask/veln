% 1: float::from_int; 2: int::from_float. The declarations are already resolved.
check(direct(1,[int],float,row([],[])),
      call(1,[arg(int,accepted)]),float,row([],[])).
check(direct(2,[float],adt(builtin,'Option',[int]),row([],[])),
      call(2,[arg(float,accepted)]),adt(builtin,'Option',[int]),row([],[])).

% References retain the pure monomorphic signatures.
synth(declared(1,fn([int],none,float,row([],[]))),
      reference(1),fn([int],none,float,row([],[])),row([],[])).
synth(declared(2,fn([float],none,adt(builtin,'Option',[int]),row([],[]))),
      reference(2),fn([float],none,adt(builtin,'Option',[int]),row([],[])),row([],[])).
