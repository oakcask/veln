binding_type(record([x-int]),[],record([x-int])).
binding_type(adt(builtin,'Option',[record([a-int])]),[payload('Some',only),field(a)],int).
binding_type(singleton(adt(builtin,'Result',[int,string]),'Err'),[payload('Err',only)],string).
binding_type(adt(builtin,'List',[int]),[payload('Cons',head)],int).
binding_type(adt(builtin,'List',[int]),[payload('Cons',tail)],adt(builtin,'List',[int])).
