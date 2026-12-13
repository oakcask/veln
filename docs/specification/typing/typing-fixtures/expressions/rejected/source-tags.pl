source_join(adt(owner(demo,colors),color,[]),[blue,green,red],[[yes,no,no],[no,yes,no]],adt(owner(demo,colors),color,[])).
source_join(adt(owner(demo,colors),color,[]),[blue,green,red],[[yes,yes,no],[no,yes,yes]],finite_set(adt(owner(demo,colors),color,[]),[blue,green])).
source_join(adt(owner(demo,colors),color,[]),[blue,green,red],[[yes,no,no]],singleton(adt(owner(demo,colors),color,[]),green)).
joined_dictionary(source_join(adt(owner(demo,colors),color,[]),[blue,green,red],[[yes,no,no],[no,yes,no]],adt(owner(demo,colors),color,[])),contributions([int],int,int)).
