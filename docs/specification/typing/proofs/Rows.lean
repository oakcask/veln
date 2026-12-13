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

def solve (fixed a b upper : List α) : Option (List α × List α) :=
  let residual := (compose a b).filter fun x => decide (x ∉ fixed)
  if includes residual upper then some (residual, compose fixed residual) else none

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
