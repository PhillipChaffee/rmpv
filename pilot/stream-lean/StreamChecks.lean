import StreamRec.RmpvStream

/-!
A theorem "this Rust function equals that C function" counts only if it
uses no axiom beyond `propext`, `Classical.choice` and `Quot.sound`. A
stream function takes a `Stream`, and an open function its arguments too,
so these two types must be built from definitions only: an opaque type
among their fields is an axiom of every such theorem. `lake build` fails
here if one comes back.
-/

/--
info: 'rmpv_stream.stream_h.Stream' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs (whitespace := lax) in
#print axioms rmpv_stream.stream_h.Stream

/--
info: 'rmpv_stream.stream_h.StreamOpenArgs' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs (whitespace := lax) in
#print axioms rmpv_stream.stream_h.StreamOpenArgs
