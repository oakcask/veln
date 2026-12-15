/- The row universe is a parameter, not the two labels in the comparison.
   Both rigid variables and nominal labels are atoms. Only the selected
   formal is substituted. Row order and duplicate atoms are immaterial. -/
namespace Rows
variable {α : Type} [DecidableEq α]

def includes (a b : List α) : Bool := a.all fun x => decide (x ∈ b)

theorem inclusion (a b : List α) : includes a b = true ↔ ∀ x ∈ a, x ∈ b := by
  simp [includes]

theorem reflexive (a : List α) : includes a a := (inclusion ..).mpr fun _ h => h

theorem transitive {a b c : List α} (h : includes a b) (k : includes b c) : includes a c :=
  (inclusion ..).mpr fun x hx => (inclusion ..).mp k x ((inclusion ..).mp h x hx)

def compose (a b : List α) : List α := a ++ b

omit [DecidableEq α] in
theorem associative (a b c : List α) : compose (compose a b) c = compose a (compose b c) :=
  List.append_assoc ..

theorem compose_inclusion (a b upper : List α) :
    includes (compose a b) upper = true ↔ includes a upper = true ∧ includes b upper = true := by
  constructor
  · intro h
    refine ⟨(inclusion ..).mpr ?_, (inclusion ..).mpr ?_⟩
    · exact fun x hx => (inclusion ..).mp h x (List.mem_append.mpr (Or.inl hx))
    · exact fun x hx => (inclusion ..).mp h x (List.mem_append.mpr (Or.inr hx))
  · rintro ⟨ha, hb⟩
    apply (inclusion ..).mpr
    intro x hx
    rcases List.mem_append.mp hx with left | right
    · exact (inclusion ..).mp ha x left
    · exact (inclusion ..).mp hb x right

theorem compose_monotone {a b c d : List α} (ac : includes a c) (bd : includes b d) :
    includes (compose a b) (compose c d) := by
  apply (compose_inclusion ..).mpr
  refine ⟨transitive ac ((inclusion ..).mpr ?_), transitive bd ((inclusion ..).mpr ?_)⟩
  · exact fun x hx => List.mem_append.mpr (Or.inl hx)
  · exact fun x hx => List.mem_append.mpr (Or.inr hx)

def subst (formal : α) (actual row : List α) : List α :=
  row.flatMap fun x => if x = formal then actual else [x]

theorem substitution (formal : α) (actual : List α) {a b : List α} (h : includes a b) :
    includes (subst formal actual a) (subst formal actual b) := by
  apply (inclusion ..).mpr
  intro x hx
  obtain ⟨y, hy, present⟩ := List.mem_flatMap.mp hx
  exact List.mem_flatMap.mpr ⟨y, (inclusion ..).mp h y hy, present⟩

def subtract (needed fixed : List α) : List α :=
  needed.filter fun x => decide (x ∉ fixed)

-- Removing already covered atoms is equivalent to adding the fixed row to
-- a prospective upper bound. Both inclusions concern membership, not list order.
theorem residual_inclusion (needed fixed candidate : List α) :
    includes (subtract needed fixed) candidate = true ↔
    includes needed (compose fixed candidate) = true := by
  simp only [inclusion]
  constructor
  · intro h x hx
    apply List.mem_append.mpr
    by_cases covered : x ∈ fixed
    · exact Or.inl covered
    · exact Or.inr (h x (List.mem_filter.mpr ⟨hx, by simpa using covered⟩))
  · intro h x hx
    obtain ⟨present, uncovered⟩ := List.mem_filter.mp hx
    exact (List.mem_append.mp (h x present)).resolve_left (by simpa using uncovered)

def solve (fixed a b upper : List α) : Option (List α × List α) :=
  let residual := subtract (compose a b) fixed
  if includes residual upper then some (residual, compose fixed residual) else none

theorem solve_least {fixed a b upper solution invocation : List α}
    (h : solve fixed a b upper = some (solution, invocation)) :
    includes solution upper = true ∧ invocation = compose fixed solution ∧
    ∀ candidate, includes solution candidate = true ↔
      includes a (compose fixed candidate) = true ∧ includes b (compose fixed candidate) = true := by
  simp only [solve] at h
  split at h
  · rename_i admissible
    cases h
    exact ⟨admissible, rfl, fun candidate =>
      (residual_inclusion ..).trans (compose_inclusion a b (compose fixed candidate))⟩
  · contradiction

theorem solve_exists (fixed a b upper : List α) :
    (∃ solution invocation, solve fixed a b upper = some (solution, invocation)) ↔
    includes a (compose fixed upper) = true ∧ includes b (compose fixed upper) = true := by
  rw [← compose_inclusion, ← residual_inclusion]
  simp only [solve]
  split <;> simp_all

inductive Atom where | left | right | caller | formal deriving DecidableEq
open Atom
abbrev Row := List Atom

def render (r : Row) : String :=
  let labels := [(left,"left"),(right,"right")].filterMap fun (atom, owner) =>
    if atom ∈ r then some s!"ref(owner({owner},io),'Log')" else none
  let vars := [(caller,"caller"),(formal,"apply")].filterMap fun (atom, owner) =>
    if atom ∈ r then some s!"effect_var(ref(owner(demo,calls),{owner}),'E')" else none
  s!"row([{String.intercalate "," labels}],[{String.intercalate "," vars}])"

def prefixes : List Row := [[], [left], [right], [left,right]]
def callers := prefixes ++ prefixes.map (caller :: ·)
def samples := callers ++ prefixes.map (formal :: ·)

def emit (key result : String) := IO.println s!"compiler({key},{result})."

def compare : IO Unit := do
  for a in samples do
    for b in samples do
      emit s!"includes_row({render a},{render b})" (if includes a b then "accepted" else "rejected")
    for b in callers do
      emit s!"substitute_row({render a},{render b})" (render (subst formal b a))
  for a in callers do
    for b in callers do
      emit s!"compose({render a},{render b})" (render (compose a b))
  for p in prefixes do
    emit s!"result_only({render p})" s!"checked({render []},{render p})"
    for a in callers do
      for b in callers do
        for u in callers do
          let result := match solve p a b u with
            | none => "rejected"
            | some (s, i) => s!"checked({render s},{render i})"
          emit s!"solve_row({render p},{render a},{render b},{render u})" result
end Rows

def main := Rows.compare
