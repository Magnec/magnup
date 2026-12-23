"""Checks the JavaScript of a built site: site.js and every inline <script> of every page
must parse (node --check). Used by package-site.sh, so a syntax error never ships again
(a stray comma once hid every section of magnup.com).

    python3 tools/check-site-js.py OUTDIR
"""
import glob
import os
import re
import subprocess
import sys
import tempfile

out = sys.argv[1]
if subprocess.run(["node", "--version"], capture_output=True).returncode != 0:
    sys.exit("node is needed to check the site's JavaScript")
bad = 0
files = [os.path.join(out, "site.js")]
with tempfile.TemporaryDirectory() as tmp:
    for page in sorted(glob.glob(os.path.join(out, "**", "*.html"), recursive=True)):
        html = open(page, encoding="utf-8").read()
        for i, m in enumerate(re.finditer(r"<script>(.*?)</script>", html, re.S)):
            f = os.path.join(tmp, f"{len(files)}.js")
            open(f, "w", encoding="utf-8").write(m.group(1))
            files.append((f, f"{os.path.relpath(page, out)} (script {i + 1})"))
    for item in files:
        path, name = (item, os.path.relpath(item, out)) if isinstance(item, str) else item
        r = subprocess.run(["node", "--check", path], capture_output=True, text=True)
        if r.returncode != 0:
            bad += 1
            print(f"JavaScript error in {name}:\n{r.stderr.strip()}\n")
print(f"site JavaScript: {len(files)} scripts checked, {bad} with errors")
sys.exit(1 if bad else 0)
