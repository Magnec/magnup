"""Copies the example bots (sdk/*/examples) into docs/BOT-API.md and docs/BOT-API.en.md.

    python3 tools/bot-ornekleri.py

A block looks like this in the Markdown; everything between the markers is rewritten:

    <!-- example: sdk/python/examples/selam_bot.py -->
    ```python
    ...
    ```
    <!-- /example -->

`{{EX:path}}` is turned into such a block. The test `bot_docs_show_the_tested_examples`
(crates/magnupd/tests/server.rs) fails when a document and an example differ.
"""
import os
import re

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def block(path):
    code = open(os.path.join(ROOT, path), encoding="utf-8").read().rstrip("\n")
    lang = "python" if path.endswith(".py") else "js"
    return f"<!-- example: {path} -->\n```{lang}\n# {os.path.basename(path)}\n{code}\n```\n<!-- /example -->" if lang == "python" else \
        f"<!-- example: {path} -->\n```{lang}\n// {os.path.basename(path)}\n{code}\n```\n<!-- /example -->"


for doc in ("docs/BOT-API.md", "docs/BOT-API.en.md"):
    p = os.path.join(ROOT, doc)
    if not os.path.exists(p):
        continue
    s = open(p, encoding="utf-8").read()
    s = re.sub(r"\{\{EX:([^}]+)\}\}", lambda m: block(m.group(1)), s)
    s = re.sub(r"<!-- example: (\S+) -->.*?<!-- /example -->", lambda m: block(m.group(1)), s, flags=re.S)
    open(p, "w", encoding="utf-8").write(s)
    print(doc)
