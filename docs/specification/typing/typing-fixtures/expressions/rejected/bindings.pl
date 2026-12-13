binding_type(record([a-int]),[field(b)],int).
binding_type(adt(builtin,'Result',[int,string]),[payload('Err',only)],int).
binding_type(adt(builtin,'List',[int]),[payload('Cons',only)],int).
binding_type(adt(builtin,'List',[int]),[payload('Cons',tail)],int).
binding_type(singleton(adt(builtin,'Result',[int,string]),'Ok'),[payload('Err',only)],string).
