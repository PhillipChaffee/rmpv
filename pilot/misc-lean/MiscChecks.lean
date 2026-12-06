import MiscRec.RmpvMisc

/-!
A theorem "this Rust function equals that C function" counts only if it
uses no axiom beyond `propext`, `Classical.choice` and `Quot.sound`. An
opaque function of the translation is an axiom of every theorem whose Rust
side calls it. `lake build` fails here if one comes back.
-/

open Lean Elab Command in
/--
Reports, for the whole of `MiscRec.RmpvMisc`, the axioms the file declares,
and every axiom beyond `propext`, `Classical.choice` and `Quot.sound` that
a declaration of the file depends on (whether declared here or in the
Aeneas library), each with how many declarations reach it.
-/
elab "#misc_axioms" : command => do
  let env ← getEnv
  let some idx := env.getModuleIdx? `MiscRec.RmpvMisc
    | throwError "MiscRec.RmpvMisc is not imported"
  let names := env.header.moduleData[idx.toNat]!.constNames
  let declared := names.filter fun n =>
    match env.find? n with
    | some (.axiomInfo _) => true
    | _ => false
  let logic : List Name := [``propext, ``Classical.choice, ``Quot.sound]
  let mut reached : Std.HashMap Name Nat := {}
  for n in names do
    for a in ← collectAxioms n do
      unless logic.contains a do
        reached := reached.insert a (reached.getD a 0 + 1)
  let byName (a b : Name) : Bool := a.toString < b.toString
  let reachedList := (reached.toArray.qsort fun a b => byName a.1 b.1).toList.map
    fun (a, k) => m!"{a} ({k})"
  logInfo m!"declared: {(declared.qsort byName).toList}\nreached: {reachedList}"

/-!
The file declares no axiom, and no declaration of it depends on one beyond
the three of Lean's logic: the printf engine and the float conversions are
translated with their bodies, and a function that reaches the world
outside the crate (the file system, `errno`, the clock, random bytes)
takes it as an instance of the structure `host.Host`. A change that brings
an axiom back fails here and names it.
-/

/--
info: declared: []
reached: []
-/
#guard_msgs (whitespace := lax) in
#misc_axioms
