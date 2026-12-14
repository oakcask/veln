callback_solution([],[yes,no,no,no,no,no,no,no]).
callback_solution([bound([yes,no,no,no,no,no,no,no],[yes,no,no,no,no,no,no,no]),
                   bound([no,no,no,no,no,no,no,no],[no,no,no,no,no,no,no,no])],[yes,no,no,no,no,no,no,no]).
callback_solution([bound([yes,no,no,no,no,no,no,no],[no,no,no,no,no,no,no,no]),
                   bound([no,yes,no,no,no,no,no,no],[no,no,no,no,no,no,no,no])],[yes,no,no,no,no,no,no,no]).
callback_solution([bound([no,no,no,no,no,no,no,no],[no,no,no,no,no,no,no,no]),
                   bound([no,no,no,no,no,no,no,no],[no,no,no,no,no,no,no,no])],[no,yes,no,no,no,no,no,no]).
