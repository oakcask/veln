source_join(adt(owner(demo,colors),color,[]),[blue,green,red],[[no,no,no]],adt(owner(demo,colors),color,[])).
source_join(adt(owner(demo,colors),color,[]),[blue,green,red],[[yes,no]],adt(owner(demo,colors),color,[])).
joined_dictionary(contributions([],int,int),source_join(adt(owner(demo,colors),color,[]),[blue,green,red],[[yes,no,no],[no,yes,no]],adt(owner(demo,colors),color,[]))).
