synth(base(adt(builtin,'Result',[int,string])),construct('Ok',[int]),singleton(adt(builtin,'Result',[int,string]),'Ok'),row([],[])).
synth(base(adt(builtin,'Result',[int,string])),construct('Err',[string]),singleton(adt(builtin,'Result',[int,string]),'Err'),row([],[])).
synth(base(adt(builtin,'Option',[int])),construct('None',[]),singleton(adt(builtin,'Option',[int]),'None'),row([],[])).
synth(base(adt(builtin,'Option',[int])),construct('Some',[int]),singleton(adt(builtin,'Option',[int]),'Some'),row([],[])).
synth(base(adt(builtin,'List',[int])),construct('Cons',[int,adt(builtin,'List',[int])]),singleton(adt(builtin,'List',[int]),'Cons'),row([],[])).
synth(base(adt(builtin,'List',[int])),construct('Nil',[]),singleton(adt(builtin,'List',[int]),'Nil'),row([],[])).
