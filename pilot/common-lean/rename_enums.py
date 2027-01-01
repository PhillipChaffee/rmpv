"""Give the enums of rmpv-misc a name of their own in this translation.

Usage: rename_enums.py LLBC

Aeneas names the instance that reads an enum's discriminant after the last
part of the type's name alone. The translations of rmpv-misc and of
rmpv-stream hold the same enums, so the Lean files could not be imported
together. This sets, in Charon's output and before Aeneas reads it, the
field that the attribute `charon::rename` sets: `CArg` becomes `CommonCArg`.
"""

import json
import sys
from pathlib import Path


def main() -> None:
    """Rename the enums in the file named on the command line."""
    path = Path(sys.argv[1])
    llbc = json.loads(path.read_text(encoding="utf-8"))
    for decl in llbc["translated"]["type_decls"]:
        if decl is None or "Enum" not in decl["kind"]:
            continue
        meta = decl["item_meta"]
        names = [part["Ident"][0] for part in meta["name"] if "Ident" in part]
        if names[0] == "rmpv_misc":
            meta["attr_info"]["rename"] = "Common" + names[-1]
    path.write_text(json.dumps(llbc), encoding="utf-8")


main()
