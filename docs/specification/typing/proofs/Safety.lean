/- Pure closed expressions. Only Bool payloads are inspected by reduction.
   `else if` nests in the false arm, and an absent `else` expands to unit. -/
namespace Safety
inductive Ty where | bool | int | float | string | unit deriving DecidableEq
inductive Value where | flag (b : Bool) | int | float | string | unit
inductive Expr where | lit (v : Value) | branch (guard yes no : Expr)
open Expr Value

def typeOf : Value → Ty
  | flag _ => .bool | int => .int | float => .float | string => .string | unit => .unit

def synth : Expr → Option Ty
  | lit v => some (typeOf v)
  | branch c x y => if synth c = some .bool ∧ synth x = synth y then synth x else none

inductive Step : Expr → Expr → Prop where
  | condition {c d x y} : Step c d → Step (branch c x y) (branch d x y)
  | yes {x y} : Step (branch (lit (flag true)) x y) x
  | no {x y} : Step (branch (lit (flag false)) x y) y

theorem typed {c x y t} (h : synth (branch c x y) = some t) :
    synth c = some .bool ∧ synth x = some t ∧ synth y = some t := by
  rw [synth] at h
  split at h <;> grind

theorem progress {e t} (h : synth e = some t) : (∃ v, e = lit v) ∨ ∃ d, Step e d := by
  induction e generalizing t with
  | lit v => exact .inl ⟨v,rfl⟩
  | branch c x y hc _ _ =>
    have guard := (typed h).1
    right
    rcases hc guard with ⟨v,rfl⟩ | ⟨d,k⟩
    · cases v with
      | flag b => cases b; exact ⟨_,.no⟩; exact ⟨_,.yes⟩
      | _ => simp [synth,typeOf] at guard
    · exact ⟨_,.condition k⟩

theorem preservation {e d t} (h : synth e = some t) (s : Step e d) : synth d = some t := by
  induction s generalizing t with
  | yes => exact (typed h).2.1
  | no => exact (typed h).2.2
  | condition _ ih =>
    obtain ⟨guard,l,r⟩ := typed h
    rw [synth,ih guard,l,r]; simp

def name : Ty → String
  | .bool => "bool" | .int => "int" | .float => "float" | .string => "string" | .unit => "unit"

def emit (term : String) (expr : Expr) := do
  let result := match synth expr with
    | some t => s!"some({name t})"
    | none => "none"
  IO.println s!"compiler(synthesis({term}),{result})."

def compare : IO Unit := do
  let values := [flag true,int,float,string,unit]
  for c in values do
    let label := name (typeOf c)
    emit s!"literal({label})" (lit c)
    for x in values do
      for y in values do
        emit s!"conditional([{label}],[{name (typeOf x)}],{name (typeOf y)})" (branch (lit c) (lit x) (lit y))
end Safety

def main := Safety.compare
