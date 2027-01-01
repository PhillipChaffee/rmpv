import CommonRec.RmpvCommon

/-!
A theorem "this Rust function equals that C function" counts only if it
uses no axiom beyond `propext`, `Classical.choice` and `Quot.sound`.
`lake build` fails here if the translation brings one.
-/

open Lean Elab Command in
/--
Reports, for the whole of `CommonRec.RmpvCommon`, the axioms the file
declares, and every axiom beyond `propext`, `Classical.choice` and
`Quot.sound` that a declaration of the file depends on (whether declared
here or in the Aeneas library), each with how many declarations reach it.
-/
elab "#common_axioms" : command => do
  let env ← getEnv
  let some idx := env.getModuleIdx? `CommonRec.RmpvCommon
    | throwError "CommonRec.RmpvCommon is not imported"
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
the three of Lean's logic: every function of the port, and every function
of `rmpv-misc` it calls, has a body. A function that reaches the world
outside `common/` takes it as an instance of the structure `host.Host`, and
the logger as one of `host.MsgHost`.
A change that brings an axiom back fails here and names it.
-/

/--
info: declared: []
reached: []
-/
#guard_msgs (whitespace := lax) in
#common_axioms
