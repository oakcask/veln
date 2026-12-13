synth(base(adt(builtin,'Result',[int,string])),construct('Ok',[string]),singleton(adt(builtin,'Result',[int,string]),'Ok'),row([],[])).
synth(base(adt(builtin,'Result',[int,string])),construct('Err',[string]),singleton(adt(builtin,'Result',[bool,string]),'Err'),row([],[])).
synth(base(adt(builtin,'Option',[int])),construct('Some',[]),singleton(adt(builtin,'Option',[int]),'Some'),row([],[])).
synth(base(adt(builtin,'Option',[int])),construct('None',[]),singleton(adt(builtin,'Option',[int]),'Some'),row([],[])).
synth(base(adt(builtin,'List',[int])),construct('Cons',[adt(builtin,'List',[int]),int]),singleton(adt(builtin,'List',[int]),'Cons'),row([],[])).
