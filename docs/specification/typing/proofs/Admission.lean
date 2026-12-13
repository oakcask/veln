namespace Admission
inductive Status where | accepted | rejected | recovery deriving DecidableEq
open Status

structure Evidence where
  path : List String
  scalar : String
  status : Status
  deriving DecidableEq

inductive Route where
  | carry
  | push (key : String)
  | pop (key : String)
  | boundary
open Route

def allowed (e : Evidence) := e.path.isEmpty && e.status == accepted

def pathStep (r : Route) (e : Evidence) : Option (List String) := match r with
  | carry => some e.path
  | push k => if e.path.length < 8 then some (k :: e.path) else none
  | pop k => if e.path.head? == some k then some e.path.tail else none
  | boundary => if allowed e then some e.path else none

def transport (r : Route) (e : Evidence) :=
  (pathStep r e).map fun p => { e with path := p }

structure Edge where
  src : Nat
  dst : Nat
  route : Route

abbrev Facts := Nat → Evidence → Prop
abbrev Extends (a b : Facts) := ∀ v e, a v e → b v e

def step (edges : List Edge) (seeds known : Facts) : Facts := fun v e =>
  seeds v e ∨ ∃ edge ∈ edges, edge.dst = v ∧ ∃ input,
    known edge.src input ∧ transport edge.route input = some e

theorem monotone (edges seeds) {x y} (h : Extends x y) :
    Extends (step edges seeds x) (step edges seeds y) := by
  intro v e proof
  rcases proof with seed | ⟨a,m,t,i,k,out⟩
  · exact .inl seed
  · exact .inr ⟨a,m,t,i,h _ _ k,out⟩

inductive Flow (edges : List Edge) (seeds : Facts) : Nat → Evidence → Prop where
  | seed {v e} : seeds v e → Flow edges seeds v e
  | via {a i e} : a ∈ edges → Flow edges seeds a.src i → transport a.route i = some e →
      Flow edges seeds a.dst e

theorem fixed (edges seeds v e) : Flow edges seeds v e ↔ step edges seeds (Flow edges seeds) v e := by
  constructor
  · intro h
    cases h with
    | seed s => exact .inl s
    | via m f t => exact .inr ⟨_,m,rfl,_,f,t⟩
  · rintro (s | ⟨a,m,rfl,i,f,t⟩)
    · exact .seed s
    · exact .via m f t

theorem least {edges seeds known} (closed : Extends (step edges seeds known) known) :
    Extends (Flow edges seeds) known := by
  intro v e h
  induction h with
  | seed s => exact closed _ _ (.inl s)
  | via m _ t ih => exact closed _ _ (.inr ⟨_,m,rfl,_,ih,t⟩)

/- A saturated collection produced by sound insertions is unique, regardless
   of which edge ran first. This does not assert fairness of a scheduler. -/
theorem saturated {edges seeds known} (sound : Extends known (Flow edges seeds))
    (closed : Extends (step edges seeds known) known) : known = Flow edges seeds := by
  funext v e
  exact propext ⟨sound v e,least closed v e⟩

theorem reorder {xs ys : List Edge} (p : xs.Perm ys) (seeds : Facts) :
    Flow xs seeds = Flow ys seeds := by
  have same : step xs seeds = step ys seeds := by
    funext known v e
    simp only [step,p.mem_iff]
  have closed (es) : Extends (step es seeds (Flow es seeds)) (Flow es seeds) :=
    fun v e => (fixed es seeds v e).mpr
  apply saturated
  · apply least; rw [same]; exact closed ys
  · rw [← same]; exact closed xs

theorem origin {edges seeds v e} (h : Flow edges seeds v e) :
    ∃ u input, seeds u input ∧ input.scalar = e.scalar ∧ input.status = e.status := by
  induction h with
  | seed s => exact ⟨_,_,s,rfl,rfl⟩
  | via _ _ t ih =>
    obtain ⟨_,_,rfl⟩ := Option.map_eq_some_iff.mp t
    exact ih

theorem excludes {edges seeds v e} (refused : ∀ u input, seeds u input → input.status ≠ accepted)
    (h : Flow edges seeds v e) : allowed e = false := by
  obtain ⟨u,i,s,_,status⟩ := origin h
  simp [allowed,← status,refused u i s]

def render (e : Evidence) : String :=
  let status := match e.status with
    | accepted => "accepted" | rejected => "rejected" | recovery => "recovery"
  s!"evidence([{String.intercalate "," e.path}],{e.scalar},{status})"

def payloads := ["ok","err","some","head","tail"]
def payload (k : String) := s!"payload({k})"

def carriers : List (String × Route) :=
  let plain := ["alias","destructure","match_binding","block","conditional","arm","wrapper"]
  let checked := ["parameter","result","caller","callback(direct)","callback(local)"]
  plain.map (·,carry) ++ checked.map (·,boundary) ++ [("try",pop (payload "ok"))] ++
  ["x","y"].flatMap (fun k => [(s!"member({k})",push k),(s!"select({k})",pop k)]) ++
  payloads.flatMap fun k =>
    let tag := if k == "ok" || k == "err" then k else s!"pack({k})"
    [(tag,push (payload k)),(s!"unpack({k})",pop (payload k))]

def paths : List (List String) :=
  [[],["x"],["y"],[payload "ok","x"],["x",payload "ok"],List.replicate 8 "x"] ++
    payloads.map fun k => [payload k]

def compare : IO Unit := do
  for path in paths do
    for scalar in ["int","string","unit","bool","float"] do
      for status in [accepted,rejected,recovery] do
        let e : Evidence := ⟨path,scalar,status⟩
        let verdict := if allowed e then "accepted" else "rejected"
        IO.println s!"compiler(constraint({render e},{scalar}),{verdict})."
        for (name,r) in carriers do
          let output := match transport r e with
            | some value => render value
            | none => "none"
          IO.println s!"compiler(transfer({name},{render e},{output}),accepted)."
end Admission

def main := Admission.compare
