"""Build the Linux notices with the same source and Rust licence checks as macOS."""
import json
from pathlib import Path
import runpy
import subprocess
import sys

root = Path(__file__).resolve().parents[1]
notices = runpy.run_path(str(root / "mac/scripts/notices.py"))
host = next(line.split()[1] for line in subprocess.check_output(
    ["rustc", "-vV"], text=True).splitlines() if line.startswith("host:"))
items = notices["source_notices"]() + notices["crate_notices"](host)
items.append({
    "kind": "code", "name": "JSON for Modern C++",
    "url": "https://github.com/nlohmann/json", "version": "",
    "license": "MIT", "attribution": "",
    "text": ("Copyright (c) 2013-2022 Niels Lohmann\n"
             "Copyright (c) 2009 Florian Loitsch\n"
             "Copyright (c) 2008-2009 Bjoern Hoehrmann\n\n" +
             (root / "LICENSE").read_text(encoding="utf-8").split("\n\n", 2)[2]),
})
Path(sys.argv[1]).write_text(json.dumps(items, ensure_ascii=False, indent=1) + "\n",
                            encoding="utf-8")
