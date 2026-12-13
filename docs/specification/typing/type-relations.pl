% Types, Compatibility and limits: assignable(Actual, Expected).
% These are rule data, not clauses to consult.
rule(assign_refl, assignable(T, T), []).

rule(assign_state_widen,
     assignable(singleton(adt(owner(demo, states), 'State', []), _Variant),
                adt(owner(demo, states), 'State', [])), []).

rule(assign_option,
     assignable(adt(builtin, 'Option', [A]), adt(builtin, 'Option', [B])),
     [assignable(A, B)]).

% A mask denotes membership in declaration order. A complete mask denotes
% the base, not a separate refinement. Mask width distinguishes our two ADTs.
rule(state_ready, mask(singleton(adt(owner(demo,states),'State',[]),'Ready'),[yes,no]), []).
rule(state_closed, mask(singleton(adt(owner(demo,states),'State',[]),'Closed'),[no,yes]), []).
rule(state_all, mask(adt(owner(demo,states),'State',[]),[yes,yes]), []).
rule(signal_amber, mask(singleton(adt(owner(demo,states),'Signal',[]),'Amber'),[yes,no,no]), []).
rule(signal_green, mask(singleton(adt(owner(demo,states),'Signal',[]),'Green'),[no,yes,no]), []).
rule(signal_red, mask(singleton(adt(owner(demo,states),'Signal',[]),'Red'),[no,no,yes]), []).
rule(signal_amber_green, mask(finite_set(adt(owner(demo,states),'Signal',[]),['Amber','Green']),[yes,yes,no]), []).
rule(signal_amber_red, mask(finite_set(adt(owner(demo,states),'Signal',[]),['Amber','Red']),[yes,no,yes]), []).
rule(signal_green_red, mask(finite_set(adt(owner(demo,states),'Signal',[]),['Green','Red']),[no,yes,yes]), []).
rule(signal_all, mask(adt(owner(demo,states),'Signal',[]),[yes,yes,yes]), []).

rule(union_empty, mask_union([],[],[]), []).
rule(union_present, mask_union([yes|A],[_|B],[yes|C]), [mask_union(A,B,C)]).
rule(union_absent, mask_union([no|A],[X|B],[X|C]), [mask_union(A,B,C)]).
rule(assign_signal_subset, assignable(A,B),
     [mask(A,[X,Y,Z]),mask(B,M),mask_union([X,Y,Z],M,M)]).

rule(join_refl, join(T,T,T), []).
rule(join_finite, join(A,B,C), [mask(A,X),mask(B,Y),mask_union(X,Y,Z),mask(C,Z)]).
rule(join_option, join(adt(builtin,'Option',[A]),adt(builtin,'Option',[B]),adt(builtin,'Option',[C])),
     [join(A,B,C)]).
rule(meet_left, meet(A,B,A), [assignable(A,B)]).
rule(meet_right, meet(A,B,B), [assignable(B,A)]).
