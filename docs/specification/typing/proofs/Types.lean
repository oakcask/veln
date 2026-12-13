/- A contributed lower bound must be one of its inputs. In particular,
   incomparable masks have no contributed meet, even if they overlap. -/
namespace Types
section Contributed
variable {α : Type} (r : α → α → Prop) [DecidableRel r]

def lower (x y : α) := if r x y then some x else if r y x then some y else none

variable (refl : ∀ x, r x x) (trans : ∀ x y z, r x y → r y z → r x z)
  (anti : ∀ x y, r x y → r y x → x = y)

include refl in
theorem lower_self (x : α) : lower r x x = some x := by simp [lower, refl]

include anti in
theorem lower_comm (x y : α) : lower r x y = lower r y x := by
  unfold lower
  grind

include refl in
theorem lower_bound {x y z : α} (h : lower r x y = some z) : r z x ∧ r z y := by
  unfold lower at h
  grind

include trans in
theorem lower_assoc {x y z a b : α} (h : lower r x y = some a) (k : lower r y z = some b) :
    lower r a z = lower r x b := by
  unfold lower at *
  grind
end Contributed

abbrev sub (x y : Nat) := x ||| y = y

theorem sub_refl (x : Nat) : sub x x := Nat.or_self x

theorem sub_trans (x y z : Nat) (h : sub x y) (k : sub y z) : sub x z := by
  unfold sub at *
  rw [← k, ← Nat.or_assoc, h]

theorem sub_anti (x y : Nat) (h : sub x y) (k : sub y x) : x = y := by
  unfold sub at *
  rw [Nat.or_comm, h] at k
  exact k.symm

/- In the comparison core every shape has at most one covariant and one
   contravariant mask. A fixed argument participates in identity; a phantom
   participates only in exact identity and bound admission. -/
structure Ty where
  shape : String
  pos : Nat := 0
  neg : Nat := 0
  fixed : Nat := 0
  phantom : Nat := 0
  deriving DecidableEq

abbrev fits (x y : Ty) := x.shape = y.shape ∧ x.fixed = y.fixed ∧ sub x.pos y.pos ∧ sub y.neg x.neg
abbrev admits (x y : Ty) := fits x y ∧ x.phantom = y.phantom

theorem reflexive (x : Ty) : fits x x := ⟨rfl,rfl,sub_refl _,sub_refl _⟩

theorem transitive (x y z : Ty) (h : fits x y) (k : fits y z) : fits x z :=
  ⟨h.1.trans k.1,h.2.1.trans k.2.1,sub_trans _ _ _ h.2.2.1 k.2.2.1,sub_trans _ _ _ k.2.2.2 h.2.2.2⟩

theorem antisym (x y : Ty) (h : admits x y) (k : admits y x) : x = y := by
  have hp := sub_anti _ _ h.1.2.2.1 k.1.2.2.1
  have hn := sub_anti _ _ k.1.2.2.2 h.1.2.2.2
  cases x; cases y; simp_all [admits, fits]

abbrev meet := lower admits

theorem meet_self (x) : meet x x = some x := lower_self admits (fun t => ⟨reflexive t,rfl⟩) x
theorem meet_comm (x y) : meet x y = meet y x := lower_comm admits antisym x y
theorem meet_bound {x y z} (h : meet x y = some z) : fits z x ∧ fits z y := by
  have b := lower_bound admits (fun t => ⟨reflexive t,rfl⟩) h
  exact ⟨b.1.1,b.2.1⟩
theorem meet_assoc {x y z a b} (h : meet x y = some a) (k : meet y z = some b) :
    meet a z = meet x b := lower_assoc admits
      (fun x y z p q => ⟨transitive x y z p.1 q.1,p.2.trans q.2⟩) h k

abbrev same (x y : Ty) := x.shape = y.shape ∧ x.fixed = y.fixed ∧ x.phantom = y.phantom

def join (x y : Ty) : Option Ty :=
  if same x y then (lower sub x.neg y.neg).map fun n => {x with pos := x.pos ||| y.pos, neg := n}
  else none

theorem join_self (x) : join x x = some x := by
  simp [join,same,lower_self sub sub_refl,Nat.or_self]

theorem join_comm (x y) : join x y = join y x := by
  unfold join
  rw [lower_comm sub sub_anti, Nat.or_comm]
  split <;> split <;> simp_all [same] <;> grind

theorem joined {x y z} (h : join x y = some z) :
    same x y ∧ ∃ n, lower sub x.neg y.neg = some n ∧ {x with pos := x.pos ||| y.pos, neg := n} = z := by
  unfold join at h
  split at h
  · exact ⟨by assumption,Option.map_eq_some_iff.mp h⟩
  · contradiction

theorem join_bound {x y z} (h : join x y = some z) : fits x z ∧ fits y z := by
  obtain ⟨⟨s,f,_⟩,n,l,rfl⟩ := joined h
  have b := lower_bound sub sub_refl l
  have u (a b : Nat) : sub a (a ||| b) := by simp [sub, ← Nat.or_assoc, Nat.or_self]
  exact ⟨⟨rfl,rfl,u ..,b.1⟩,⟨s.symm,f.symm,by dsimp; rw [Nat.or_comm]; exact u ..,b.2⟩⟩

theorem join_assoc {x y z a b} (h : join x y = some a) (k : join y z = some b) :
    join a z = join x b := by
  obtain ⟨⟨s,f,p⟩,m,l,rfl⟩ := joined h
  obtain ⟨⟨t,g,q⟩,n,r,rfl⟩ := joined k
  simp [join,same,s,f,p,t,g,q,Nat.or_assoc,lower_assoc sub sub_trans l r]

inductive Variance where | positive | negative | fixed | ignored
open Variance

/- Each field is represented by its number of enclosing input positions. -/
def variance (depths : List Nat) :=
  match depths.any (· % 2 == 0), depths.any (· % 2 == 1) with
  | true, false => positive
  | false, true => negative
  | true, true => fixed
  | false, false => ignored

def source (shape : String) (v : Variance) (x : Nat) : Ty := match v with
  | positive => {shape, pos := x}
  | negative => {shape, neg := x}
  | fixed => {shape, fixed := x}
  | ignored => {shape, phantom := x}

theorem direction (s v x y) : fits (source s v x) (source s v y) ↔
    match v with
    | positive => sub x y
    | negative => sub y x
    | fixed => x = y
    | ignored => True := by
  cases v <;> simp [source,fits]

theorem fields (s : String) (ds : List Nat) (x y : Nat)
    (h : fits (source s (variance ds) x) (source s (variance ds) y)) (d : Nat) (hd : d ∈ ds) :
    if d % 2 = 0 then sub x y else sub y x := by
  have arg := (direction ..).mp h
  unfold variance at arg
  split
  · rename_i even
    have pos : ds.any (· % 2 == 0) = true := List.any_eq_true.mpr ⟨d,hd,by simp [even]⟩
    rw [pos] at arg
    cases e : ds.any (· % 2 == 1) <;> simp [e] at arg
    · exact arg
    · rw [arg]; exact sub_refl _
  · have odd : d % 2 = 1 := by omega
    have neg : ds.any (· % 2 == 1) = true := List.any_eq_true.mpr ⟨d,hd,by simp [odd]⟩
    rw [neg] at arg
    cases e : ds.any (· % 2 == 0) <;> simp [e] at arg
    · exact arg
    · rw [arg]; exact sub_refl _

abbrev Sample := Ty × String

def classes : List (String × List Nat) :=
  [("Producer",[0]),("Consumer",[1]),("Fixed",[0,1]),("Ignored",[]),("Twice",[2])]

def nominal (name args : String) := s!"adt(owner(demo,states),'{name}',[{args}])"

def masks (name : String) (names : List String) : List (Nat × String) := Id.run do
  let base := nominal name ""
  let mut out := []
  for i in [1:2^names.length] do
    let tags := names.zipIdx.filterMap fun (tag,j) => if i.testBit j then some s!"'{tag}'" else none
    let term := if tags.length == names.length then base else match tags with
      | [tag] => s!"singleton({base},{tag})"
      | _ => s!"finite_set({base},[{String.intercalate "," tags}])"
    out := (i,term) :: out
  return out

def samples : List Sample := Id.run do
  let states := masks "State" ["Ready","Closed"]
  let primitives := ["int","string","unit"].map fun name => (0,name)
  let mut out := []
  for (mask, term) in primitives ++ states do
    let mut key := if mask == 0 then term else "State"
    let mut wire := term
    for _ in [:3] do
      out := ({shape := key, pos := mask},wire) :: out
      key := "Option/" ++ key
      wire := s!"adt(builtin,'Option',[{wire}])"
  for (mask,term) in masks "Signal" ["Amber","Green","Red"] do
    out := ({shape := "Signal",pos := mask},term) :: out
  for (m,t) in states do
    for (name,ds) in classes do
      out := (source name (variance ds) m, nominal name t) :: out
    out := ({shape := "nullary",pos := m},s!"fn([],none,{t},row([],[]))") :: out
    for (n,u) in states do
      out := ({shape := "fixed",pos := m,neg := n},s!"fn([{u}],none,{t},row([],[]))") :: out
      out := ({shape := "rest",pos := m,neg := n},s!"fn([],some({u}),{t},row([],[]))") :: out
  return out

def result : Option Ty → IO String
  | none => pure "none"
  | some ty => do
    let some (_,wire) := samples.find? (·.1 == ty) | throw (IO.userError "Bound outside sample")
    return s!"some({wire})"

def emit (key value : String) := IO.println s!"compiler({key},{value})."
def answer (p : Prop) [Decidable p] := if p then "accepted" else "rejected"

def compare : IO Unit := do
  for (name,ds) in classes do
    emit s!"variance('{name}')" (match variance ds with
      | positive => "covariant" | negative => "contravariant"
      | fixed => "invariant" | ignored => "irrelevant")
  for (a,x) in samples do
    for (b,y) in samples do
      emit s!"exact({x},{y})" (answer (a = b))
      emit s!"assignable({x},{y})" (answer (fits a b))
      emit s!"join({x},{y})" (← result (join a b))
      emit s!"meet({x},{y})" (← result (meet a b))
end Types

def main := Types.compare
