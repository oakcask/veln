generic_helper(list_nil,[string],[],adt(builtin,'List',[string])).
generic_helper(vec_map,[int,string],[adt(builtin,'Vec',[int]),fn([int],none,string,row([],[]))],adt(builtin,'Vec',[string])).
generic_helper(result_map,[int,string,bool],[adt(builtin,'Result',[int,bool]),fn([int],none,string,row([],[]))],adt(builtin,'Result',[string,bool])).
generic_helper(dict_insert,[string,int],[adt(builtin,'Dict',[string,int]),string,int],adt(builtin,'Dict',[string,int])).
generic_helper(option_unwrap_or,[int],[adt(builtin,'Option',[int]),int],int).
