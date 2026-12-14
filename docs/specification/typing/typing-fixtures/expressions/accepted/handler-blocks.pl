handler_block([no,no],[],unit,[no,no]).
handler_block([no,no],[line(statement,bool,[no,yes])],unit,[no,yes]).
handler_block([no,no],[line(statement,unit,[yes,no]),line(expr,int,[no,yes])],int,[yes,yes]).
