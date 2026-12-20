:- module(typing_rules_export, [read_rules/2, export_rules/2]).
:- use_module('../executable-spec-source.pl').

% Projection and checking consume the same closed rule language. There is
% no executable orchestration in the source, so every rule is projected.
read_rules(Path, Rules) :-
    read_spec_terms(Path, [], Terms),
    ( Terms == [] -> throw(error(empty_typing_rules(Path), _)) ; true ),
    maplist(checked_rule, Terms, Rules, Ids),
    msort(Ids, Sorted),
    ( append(_, [Duplicate, Duplicate | _], Sorted) ->
        throw(error(duplicate_rule_id(Duplicate), _))
    ; true ).

checked_rule(line(Line, Term), Term, Id) :-
    ( nonvar(Term), Term = rule(Id, Conclusion, Premises),
      atom(Id), atom_codes(Id, [First | Rest]), between(0'a, 0'z, First),
      maplist(id_code, Rest), judgement(Conclusion), functor(Conclusion, Head, _), Head \== source_classes,
      is_list(Premises), maplist(judgement, Premises) -> true
    ; throw(error(invalid_typing_rule(Line, Term), _)) ).

id_code(Code) :- between(0'a, 0'z, Code).
id_code(Code) :- between(0'0, 0'9, Code).
id_code(0'_).

% No dynamic calls, control operators, arithmetic or side effects. This
% vocabulary is exhaustive even for rules not exercised by fixtures.
judgement(Goal) :-
    nonvar(Goal), functor(Goal, Name, Arity),
    memberchk(Name/Arity, [handler_arguments/2, handler_block/4, handler_conditional/5, handle_result/4, handler_row/3, callsite_type/1, runtime_signature/4, recv_signature/4, channel_result_assignment/2, recv_admission/3, recv_types/3, send_signature/4, sender_signature/5, task_join_signature/4, task_creation_signature/4, task_explicit_signature/5, task_cancel_signature/4, select_many_signature/5, select_pair_signature/5, select_many_types/2, select_many_result/2, bounded_signature/4, inferred_constructor/3, repeated_constructor/3, vector_payload_constructor/3, payload_column/3, projected_some/3, contextual_constructor/4, constructor_slots/2, arm_constructor/3, arm_residual/5, schema_signature/4, schema_admission/3, explicit_scalar/5, perform_result/3, arm_unchanged/1, arm_temporary_field/2, disjoint_field_paths/2, distinct_field_labels/2, hole_context/2, fixed_arity_refusal/2, pipeline_arguments/3, pipeline_target_refusal/1, operator/4, numeric_operand_refusal/4, delayed_vector_context/1, literal_operator_operand/2, constant_int/2, int_prefix_value/3, int_binary_value/4, divisor_operator/1, divisor_admission/2, divisor_refusal/2, signed64/2, no_constant_int/1, refused_argument_prefix/1, shift_count/1, nonzero_integer/1, operator_family/2, same_numeric_operands/2, equality_operands/2, equality_primitive/1, equality_base/4, equality_args/4, equality_builtin_variances/2, equality_parameter_args/3, equality_fields/2, source_classes/2, source_arguments/3, assignable/2, variant_member/2, variant_subset/2, mask/2, joined_conditional/2, joined_dictionary/2, joined_column/1,
        source_join/4, union_masks/3, selected_tags/4, union_type/4,
        mask_union/3, join/3, meet/3, contributed_bound/2, contribution/2,
        exact/2, variance/2, classify/2, payloads/2, occurrences/2, occurs_in/2,
        compare_arg/3, join_arg/4, admitted/2, inputs/2, rest_input/2, effect_subset/2, effect_member/2, input_bounds/3, rest_bound/3,
        labels/3, tails/3, row_bits/2, includes_row/2, compose/3, substitute_row/3,
        callback_solution/2, residual/3, solve_row/6, result_only/3, factory_result/3, target/5, target_leaf/2, synth/4, check/4, fixed_arguments/2, select_field/3, required_fields/2,
        same_elements/2, accepts_each/2, contributions/3, contribution_join/3, binary_tags/3, instantiate/4, instantiate_all/4, instantiate_fields/4, result_parts/3, propagation_scope/2, propagation_operand/2, fixed_helper/3, byte_integer_helpers/2, generic_helper/4, query/4, unary_query_call/5, provider_state_types/5, provider_state_type/2, provider_update_types/6, provider_update_callback/4, binding_type/3, pattern_position/3, source_payloads/4, constructor_payloads/3,
        constraint/2, callback_binding/3, transport/3, producer/3, refused_inputs/1, alternatives/2, same_witnesses/2, recovered_argument/6, publish_callback/5, saved_invocation/3, partial_members/1, complete_members/3, aggregate_type/3, aggregate_context/4, joint_context/2, wrapper_result/3]).

export_rules(Path, Output) :-
    read_rules(Path, Rules),
    format(Output, '# Typing rules~n', []),
    maplist(write_rule(Output), Rules).

write_rule(Output, rule(Id, Conclusion, Premises)) :-
    numbervars(Conclusion-Premises, 0, _),
    maplist(rule_line, [Conclusion | Premises], [Below | Above]),
    maplist(string_length, [Below | Above], Widths), max_list(Widths, Width),
    format(Output, '~n## ~w~n~n```text~n', [Id]),
    forall(member(Line, Above), format(Output, '~s~n', [Line])),
    format(Output, '~*c~n~s~n```~n', [Width, 0'-, Below]).

rule_line(Term, Text) :-
    with_output_to(string(Text), write_term(Term, [quoted(true), numbervars(true)])).
