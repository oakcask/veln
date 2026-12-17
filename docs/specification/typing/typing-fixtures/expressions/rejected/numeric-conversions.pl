% Already typed arguments do not implicitly convert to the parameter type.
synth(direct(1,[int],float,row([],[])),
      call(1,[arg(float,accepted)]),float,row([],[])).
synth(direct(2,[float],adt(builtin,'Option',[int]),row([],[])),
      call(2,[arg(int,accepted)]),adt(builtin,'Option',[int]),row([],[])).

% A well-typed call's result still must be assignable to the expected type.
check(direct(1,[int],float,row([],[])),
      call(1,[arg(int,accepted)]),int,row([],[])).

% A function annotation cannot change the conversion input type.
check(bound(convert,fn([int],none,float,row([],[]))),
      local(convert),fn([float],none,float,row([],[])),row([],[])).
