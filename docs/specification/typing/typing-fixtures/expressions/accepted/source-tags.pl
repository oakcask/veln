source_join(adt(owner(demo,colors),color,[]),[blue,green,red],[[yes,no,no],[yes,no,no]],singleton(adt(owner(demo,colors),color,[]),blue)).
source_join(adt(owner(demo,colors),color,[]),[blue,green,red],[[no,yes,no],[yes,no,no]],finite_set(adt(owner(demo,colors),color,[]),[blue,green])).
source_join(adt(owner(demo,colors),color,[]),[blue,green,red],[[yes,yes,no],[no,yes,yes]],adt(owner(demo,colors),color,[])).
joined_dictionary(contributions([int],int,int),source_join(adt(owner(demo,colors),color,[]),[blue,green,red],[[yes,no,no],[no,yes,no]],finite_set(adt(owner(demo,colors),color,[]),[blue,green]))).
