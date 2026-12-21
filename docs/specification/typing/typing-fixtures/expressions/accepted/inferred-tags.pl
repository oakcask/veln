synth([],vec([singleton(adt(builtin,'Option',[int]),'Some'),singleton(adt(builtin,'Option',[int]),'None')]),adt(builtin,'Vec',[adt(builtin,'Option',[int])]),row([],[])).
synth([],arms([singleton(adt(builtin,'List',[string]),'Nil'),singleton(adt(builtin,'List',[string]),'Cons')]),adt(builtin,'List',[string]),row([],[])).
synth([],conditional([bool],[singleton(adt(builtin,'Result',[int,string]),'Err')],singleton(adt(builtin,'Result',[int,string]),'Ok')),adt(builtin,'Result',[int,string]),row([],[])).
synth([],dict([int,int],[singleton(adt(builtin,'Option',[int]),'Some'),singleton(adt(builtin,'Option',[int]),'Some')]),adt(builtin,'Dict',[int,singleton(adt(builtin,'Option',[int]),'Some')]),row([],[])).
synth([],arms([singleton(adt(builtin,'Option',[int]),'Some'),adt(builtin,'Option',[int]),singleton(adt(builtin,'Option',[int]),'None')]),adt(builtin,'Option',[int]),row([],[])).
synth([],conditional([bool],[singleton(adt(builtin,'Option',[int]),'Some')],singleton(adt(builtin,'Option',[int]),'None')),adt(builtin,'Option',[int]),row([],[])).
