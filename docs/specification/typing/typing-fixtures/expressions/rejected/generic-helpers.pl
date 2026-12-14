generic_helper(list_nil,[],[],adt(builtin,'List',[string])).
generic_helper(vec_map,[string,int],[adt(builtin,'Vec',[int]),fn([int],none,string,row([],[]))],adt(builtin,'Vec',[string])).
generic_helper(result_map,[int,string,bool],[adt(builtin,'Result',[int,bool]),fn([int],none,string,row([],[]))],adt(builtin,'Result',[string,int])).
generic_helper(dict_insert,[string,int],[adt(builtin,'Dict',[string,int]),int,string],adt(builtin,'Dict',[string,int])).
generic_helper(option_unwrap_or,[int],[adt(builtin,'Option',[int]),bool],int).
generic_helper(list_reverse,[int],[adt(builtin,'List',[int])],adt(builtin,'List',[string])).
