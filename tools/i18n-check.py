#!/usr/bin/env python3
"""Checks Magnup's translation files (docs/COK-DIL.md §5).

Three sources: the server (`crates/magnupd/locales/*.json`), the panel
(`crates/magnupd/web/locales/*.json`) and the app (`app/lib/l10n/app_*.arb`).

For every source (a set of per-language files plus the code that uses their keys):

* every file parses and holds only strings (ARB `@` metadata entries are skipped);
* every language has exactly the keys of the source language (missing / extra keys);
* every message is valid ICU MessageFormat (the subset the project uses: `{name}`,
  `{n, number}`, `{n, plural, …}`, `{x, select, …}`, `#`, apostrophe quoting), and plural
  branches use CLDR categories or `=N`;
* a translation uses the same placeholders as the source message;
* every key the code uses exists, and every key in the files is used somewhere.

App (ARB) only, in addition:

* keys are lowerCamelCase (gen-l10n turns them into Dart getters), `@@locale` matches the
  file name, `@key.placeholders` matches the English text and plural arguments have a
  number type;
* Turkish text still written in Dart code (heuristic). Ignoring a literal on purpose: put
  `i18n-ignore` in a comment on its line, or wrap the lines in `// i18n-ignore-start` /
  `// i18n-ignore-end`. Other exceptions are listed in tools/i18n-allow.txt (a path skips
  the whole file; `path | text` skips literals containing text).

`--verbose` also prints warnings (a translation not using every placeholder).

Run from anywhere: `python3 tools/i18n-check.py` (exit status 1 on errors). Python 3,
standard library only. The Rust test `i18n::tests::checker_passes` runs it.

Adding a JSON source: append to SOURCES below. `usage` lists the
code files and the regular expressions whose first group is a key (or a key pattern with
`{…}` parts, for keys built at run time); `complete` lists the languages that must have
every key (others may be partial: they fall back at run time).
"""

import glob
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# A literal that looks like a key: `area.topic.detail`, lower case.
KEY_LITERAL = r'"([a-z][a-z0-9_]*(?:\.[a-z0-9_{}]+)+)"'

SOURCES = [
    {
        "name": "server",
        "files": "crates/magnupd/locales/{lang}.json",
        "source": "en",
        "complete": ["en", "tr"],
        "usage": [
            {
                "glob": "crates/magnupd/src/**/*.rs",
                # Where a key is certainly meant: `tx!("key", …)`, `tx!(&format!("a.{x}.b"))`,
                # `i18n::t(lang, "key", …)`. Such a key must exist.
                "strict": [
                    r'tx!\(\s*&?(?:format!\(\s*)?"([a-z][a-z0-9_]*(?:\.[a-z0-9_{}]+)+)"',
                    r'i18n::t\(\s*[^,()]+,\s*"([a-z][a-z0-9_]*(?:\.[a-z0-9_]+)+)"',
                    r'\bt\(\s*[^,()]+,\s*&format!\(\s*"([a-z][a-z0-9_]*(?:\.[a-z0-9_{}]+)+)"',
                ],
                # Any literal equal to a key counts as a use (tables of keys).
                "loose": [KEY_LITERAL],
            }
        ],
    },
    {
        "name": "panel",
        "files": "crates/magnupd/web/locales/{lang}.json",
        "source": "en",
        "complete": ["en", "tr"],
        "usage": [
            {
                "glob": "crates/magnupd/web/*.html",
                "strict": [
                    r"""\bt\(\s*['"`]([a-z][a-z0-9_]*(?:\.[a-z0-9_{}$]+)+)['"`]""",
                    r"""data-i18n(?:-[a-z]+)?=["']([a-z][a-z0-9_]*(?:\.[a-z0-9_]+)+)["']""",
                ],
                "loose": [r"""['"`]([a-z][a-z0-9_]*(?:\.[a-z0-9_]+)+)['"`]"""],
            }
        ],
    },
]

PLURAL_CATEGORIES = {"zero", "one", "two", "few", "many", "other"}


class IcuError(Exception):
    pass


def parse_icu(msg, kinds=None):
    """Parses a message; returns the set of argument names. Raises IcuError.
    `kinds`, when given, receives {argument: 'number' | 'plural' | 'select'}."""
    names = set()
    parse_icu.kinds = kinds if kinds is not None else {}
    pos = parse_nodes(msg, 0, False, names)
    if pos < len(msg):
        raise IcuError(f"unexpected '}}' at {pos}")
    return names


def parse_nodes(s, pos, in_plural, names):
    while pos < len(s):
        c = s[pos]
        if c == "'":
            nxt = s[pos + 1] if pos + 1 < len(s) else ""
            if nxt == "'":
                pos += 2
            elif nxt in "{}" or (in_plural and nxt == "#"):
                end = pos + 1
                while end < len(s):
                    if s[end] == "'":
                        if end + 1 < len(s) and s[end + 1] == "'":
                            end += 2
                            continue
                        break
                    end += 1
                pos = end + 1
            else:
                pos += 1
        elif c == "{":
            pos = parse_arg(s, pos + 1, names)
        elif c == "}":
            return pos
        else:
            pos += 1
    return pos


def skip_ws(s, pos):
    while pos < len(s) and s[pos].isspace():
        pos += 1
    return pos


def word(s, pos):
    pos = skip_ws(s, pos)
    start = pos
    while pos < len(s) and not s[pos].isspace() and s[pos] not in ",{}":
        pos += 1
    return s[start:pos], skip_ws(s, pos)


def parse_arg(s, pos, names):
    name, pos = word(s, pos)
    if not name or not re.fullmatch(r"\w+", name):
        raise IcuError(f"bad argument name '{name}'")
    names.add(name)
    if pos < len(s) and s[pos] == "}":
        return pos + 1
    if pos >= len(s) or s[pos] != ",":
        raise IcuError(f"'{name}': missing '}}'")
    kind, pos = word(s, pos + 1)
    parse_icu.kinds[name] = kind
    if kind == "number":
        if pos < len(s) and s[pos] == ",":
            _, pos = word(s, pos + 1)
        if pos >= len(s) or s[pos] != "}":
            raise IcuError(f"'{name}': missing '}}'")
        return pos + 1
    if kind not in ("plural", "select"):
        raise IcuError(f"'{name}': unknown type '{kind}'")
    if pos >= len(s) or s[pos] != ",":
        raise IcuError(f"'{name}': missing ',' after {kind}")
    pos += 1
    selectors = []
    while True:
        sel, pos = word(s, pos)
        if not sel:
            break
        if sel.startswith("offset:"):
            continue
        if pos >= len(s) or s[pos] != "{":
            raise IcuError(f"'{name}': '{sel}' needs a {{…}} branch")
        pos = parse_nodes(s, pos + 1, kind == "plural", names)
        if pos >= len(s) or s[pos] != "}":
            raise IcuError(f"'{name}': branch '{sel}' is not closed")
        pos += 1
        if kind == "plural" and not (sel.startswith("=") or sel in PLURAL_CATEGORIES):
            raise IcuError(f"'{name}': unknown plural category '{sel}'")
        selectors.append(sel)
    if "other" not in selectors:
        raise IcuError(f"'{name}': an 'other' branch is required")
    if pos >= len(s) or s[pos] != "}":
        raise IcuError(f"'{name}': missing '}}'")
    return pos + 1


def load(path):
    with open(path, encoding="utf-8") as f:
        data = json.load(f)
    if not isinstance(data, dict):
        raise ValueError("not a JSON object")
    out = {}
    for k, v in data.items():
        if k.startswith("@"):  # ARB metadata
            continue
        if not isinstance(v, str):
            raise ValueError(f"'{k}' is not a string")
        out[k] = v
    return out


def pattern_regex(key):
    """A key with `{…}` (or `${…}`) parts, as built at run time, to a regex."""
    parts = re.split(r"\$?\{[^}]*\}", key)
    return re.compile("^" + "[a-z0-9_]+".join(re.escape(p) for p in parts) + "$")


def check_source(src):
    errors, notes = [], []
    pattern = os.path.join(ROOT, src["files"])
    paths = {}
    for p in sorted(glob.glob(pattern.replace("{lang}", "*"))):
        lang = os.path.basename(p).rsplit(".", 1)[0]
        lang = re.sub(r"^app_", "", lang)
        paths[lang] = p
    if src["source"] not in paths:
        return [f"{src['name']}: no source file for '{src['source']}' ({pattern})"], notes
    cats = {}
    for lang, p in paths.items():
        try:
            cats[lang] = load(p)
        except (ValueError, json.JSONDecodeError) as e:
            errors.append(f"{src['name']}/{lang}: {e}")
    if errors:
        return errors, notes
    base = cats[src["source"]]
    args = {}
    for lang, cat in cats.items():
        for k, v in cat.items():
            try:
                names = parse_icu(v)
            except IcuError as e:
                errors.append(f"{src['name']}/{lang}: '{k}': ICU syntax: {e}")
                continue
            if lang == src["source"]:
                args[k] = names
            else:
                args.setdefault(("t", lang, k), names)
    for lang, cat in cats.items():
        if lang == src["source"]:
            continue
        missing = sorted(set(base) - set(cat))
        extra = sorted(set(cat) - set(base))
        if missing and lang in src["complete"]:
            errors.append(f"{src['name']}/{lang}: {len(missing)} missing: " + ", ".join(missing[:20]))
        elif missing:
            notes.append(f"{src['name']}/{lang}: {len(missing)} not translated yet (English is shown)")
        if extra:
            errors.append(f"{src['name']}/{lang}: {len(extra)} keys not in {src['source']}: " + ", ".join(extra[:20]))
        for k in set(cat) & set(base):
            mine = args.get(("t", lang, k))
            if mine is not None and k in args and mine != args[k]:
                errors.append(f"{src['name']}/{lang}: '{k}': placeholders {sorted(mine)} ≠ {src['source']} {sorted(args[k])}")
    # Keys in code.
    used, loose, patterns = set(), set(), []
    for u in src["usage"]:
        strict = [re.compile(p) for p in u["strict"]]
        loosers = [re.compile(p) for p in u.get("loose", [])]
        for path in glob.glob(os.path.join(ROOT, u["glob"]), recursive=True):
            if os.path.basename(path) == "i18n.rs":
                continue  # the module's own tests use made-up keys
            with open(path, encoding="utf-8") as f:
                text = f.read()
            for r in strict:
                for m in r.finditer(text):
                    k = m.group(1)
                    if "{" in k:
                        patterns.append((pattern_regex(k), k, path))
                    else:
                        used.add((k, path))
            for r in loosers:
                for m in r.finditer(text):
                    loose.add(m.group(1))
    for k, path in sorted(used):
        if k not in base:
            errors.append(f"{src['name']}: '{k}' used in {os.path.relpath(path, ROOT)} but missing from {src['source']}")
    seen = {k for k, _ in used} | loose
    for rx, k, path in patterns:
        if not any(rx.match(x) for x in base):
            errors.append(f"{src['name']}: no key matches '{k}' ({os.path.relpath(path, ROOT)})")
    unused = sorted(k for k in base if k not in seen and not any(rx.match(k) for rx, _, _ in patterns))
    if unused:
        errors.append(f"{src['name']}: {len(unused)} unused keys: " + ", ".join(unused[:40]))
    counts = ", ".join(f"{lang} {len(c)}" for lang, c in sorted(cats.items()))
    notes.append(f"{src['name']}: {counts} keys")
    return errors, notes


# --------------------------------------------------------------------------- app (ARB, Dart)

APP = os.path.join(ROOT, 'app')
ARB_DIR = os.path.join(APP, 'lib', 'l10n')
ALLOW_FILE = os.path.join(ROOT, 'tools', 'i18n-allow.txt')



def arb_load(path):
    with open(path, encoding='utf-8') as f:
        return json.load(f)


def arb_files():
    """{locale: path}; en first."""
    out = {}
    for name in sorted(os.listdir(ARB_DIR)):
        m = re.fullmatch(r'app_(\w+)\.arb', name)
        if m:
            out[m.group(1)] = os.path.join(ARB_DIR, name)
    return out


def arb_messages(d):
    return {k: v for k, v in d.items() if not k.startswith('@') and isinstance(v, str)}


def arb_check_keys(errors, warnings):
    files = arb_files()
    if 'en' not in files:
        errors.append('app: app_en.arb (the source language) is missing')
        return {}
    en = arb_load(files['en'])
    en_msgs = arb_messages(en)
    for key, text in en_msgs.items():
        if not re.fullmatch(r'[a-z][A-Za-z0-9]*', key):
            errors.append(f'app/en: key {key!r} is not a lowerCamelCase identifier')
        kinds = {}
        try:
            names = parse_icu(text, kinds)
        except IcuError as e:
            errors.append(f'app/en: {key}: ICU syntax: {e}')
            continue
        meta = en.get('@' + key, {})
        declared = set((meta.get('placeholders') or {}).keys())
        if declared != set(names):
            errors.append(f'app/en: {key}: @{key} placeholders {sorted(declared)} != text {sorted(names)}')
        for name, kind in kinds.items():
            t = ((meta.get('placeholders') or {}).get(name) or {}).get('type')
            if kind == 'plural' and t not in ('int', 'num', 'double'):
                errors.append(f'app/en: {key}: plural placeholder {name} needs a number type')
    for loc, path in files.items():
        if loc == 'en':
            continue
        d = arb_load(path)
        if d.get('@@locale') != loc:
            errors.append(f'app/{loc}: @@locale is {d.get("@@locale")!r}')
        msgs = arb_messages(d)
        for key in en_msgs.keys() - msgs.keys():
            errors.append(f'app/{loc}: missing key {key}')
        for key in msgs.keys() - en_msgs.keys():
            errors.append(f'app/{loc}: extra key {key} (not in app_en.arb)')
        for key in msgs.keys() & en_msgs.keys():
            try:
                names = parse_icu(msgs[key])
                en_names = parse_icu(en_msgs[key])
            except IcuError as e:
                errors.append(f'app/{loc}: {key}: ICU syntax: {e}')
                continue
            extra = set(names) - set(en_names)
            if extra:
                errors.append(f'app/{loc}: {key}: placeholders not in English: {sorted(extra)}')
            missing = set(en_names) - set(names)
            if missing:
                warnings.append(f'app/{loc}: {key}: does not use {sorted(missing)}')
            if not msgs[key].strip() and en_msgs[key].strip():
                errors.append(f'app/{loc}: {key}: empty translation')
    return en_msgs


def dart_files(base):
    for dirpath, _, names in os.walk(base):
        for n in names:
            if n.endswith('.dart'):
                yield os.path.join(dirpath, n)


def is_generated(path):
    return os.path.basename(path).startswith('app_localizations')


def arb_check_unused(en_msgs, warnings, errors):
    used = set()
    pattern = re.compile(r'\.([a-z][A-Za-z0-9]*)\b')
    for path in dart_files(os.path.join(APP, 'lib')):
        if is_generated(path):
            continue
        with open(path, encoding='utf-8') as f:
            used.update(pattern.findall(f.read()))
    # Read through L10n rather than a getter name.
    used.update({'languageName', 'appName'})
    for key in sorted(en_msgs.keys() - used):
        errors.append(f'app: unused key {key}')


# --------------------------------------------------------------------------- Dart scan

TR_LETTERS = re.compile('[çğıöşüÇĞİÖŞÜ]')
# Common Turkish words that need no Turkish letter.
TR_WORDS = set('''
ve bir bu ile icin ama veya yok evet tamam iptal kapat sil kaydet ekle yeni ara kanal kanala
kanalda kanallar sunucu sunucuya sunucuda mesaj mesajlar mesaji oyun oyunlar masa masaya masana sohbet
ayarlar tema hata dakika saat saniye kez kadar daha gibi olarak yaz kim ne hepsi herkes bekle
bekleniyor puan tekrar dene acik kapali giris kullanici parola adres baglan baglanti yukleniyor
yeniden devam simdi bugun dun hafta yil gun once sonra kisi kisiler oda arama sesli goruntulu
bildirim bildirimler davet uye uyeler rol roller izin engelle sessiz kimse hic henuz bos dosya resim
video ses kayit dinle oynat duraklat cikis geri ileri sayfa liste listesi kart kartlar eller
tas taslar zar tur turnuva turnuvalar rakip berabere kazandi kaybetti beyaz siyah hamle sen siz benim
senin onun bizim komut komutlar metin sure ozel genel herkese gizli profil hesap oyna izle baslat
bitir goster gizle duzenle kopyala paylas indir yukle sec secili tumu temizle sifirla uygula onayla
reddet kabul bilgi yardim hakkinda surum guncelleme yenile dil gece renk yazi boyut kucuk buyuk orta
hazir oyuncu oyuncular sonuc kazanan tebrikler sira pas cek bitti kural kurallar aciklama baslik konu
kod istek arkadas arkadaslar rapor uyari notlar etiket etiketler kategori klasor isim takma gercek
sifre eposta telefon numara cihaz cihazlar anahtar guvenlik gizlilik dogrula yedek salon otur gir kes
durdur durum dizi soldan sona tepki titret toplam radyo filtre atla seri modlar nerede simge yoksay
'''.split())
WORD = re.compile(r'[A-Za-zçğıöşüÇĞİÖŞÜ]+')
FOLD = str.maketrans('çğıöşüÇĞİÖŞÜ', 'cgiosuCGIOSU')


def dart_literals(src):
    """(start, end, body) of each string literal; interpolations are part of the body."""
    out, i, n = [], 0, len(src)

    def end_of(i, raw):
        c = src[i]
        triple = src.startswith(c * 3, i)
        q = c * 3 if triple else c
        j = i + len(q)
        while j < n:
            if not raw and src[j] == '\\':
                j += 2
                continue
            if src.startswith(q, j):
                return j + len(q), i + len(q), j
            if not triple and src[j] == '\n':
                return j, i + 1, j
            if not raw and src.startswith('${', j):
                depth, j = 1, j + 2
                while j < n and depth:
                    if src[j] in '\'"':
                        j = end_of(j, False)[0]
                        continue
                    depth += {'{': 1, '}': -1}.get(src[j], 0)
                    j += 1
                continue
            j += 1
        return n, i + len(q), n

    while i < n:
        if src.startswith('//', i):
            j = src.find('\n', i)
            i = n if j < 0 else j
            continue
        if src.startswith('/*', i):
            j = src.find('*/', i + 2)
            i = n if j < 0 else j + 2
            continue
        raw = src[i] in 'rR' and i + 1 < n and src[i + 1] in '\'"' and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == '_'))
        if raw:
            i += 1
        if src[i] in '\'"':
            start = i - (1 if raw else 0)
            end, b0, b1 = end_of(i, raw)
            out.append((start, end, src[b0:b1]))
            i = end
            continue
        i += 1
    return out


def looks_turkish(body):
    text = re.sub(r'\$\{[^}]*\}|\$\w+', 'x', body)
    if TR_LETTERS.search(text):
        # Single characters (case folding tables) are data, not text.
        return len(text.strip()) > 2
    words = [w.translate(FOLD).lower() for w in WORD.findall(text)]
    if not words or not any(w in TR_WORDS for w in words):
        return False
    # Identifiers, paths and keys have no spaces and start lower-case.
    stripped = text.strip()
    return ' ' in stripped or stripped[:1].isupper()


def load_allow():
    files, literals = set(), {}
    if not os.path.exists(ALLOW_FILE):
        return files, literals
    with open(ALLOW_FILE, encoding='utf-8') as f:
        for line in f:
            line = line.rstrip('\n')
            if not line.strip() or line.lstrip().startswith('#'):
                continue
            if '|' in line:
                path, lit = line.split('|', 1)
                literals.setdefault(path.strip(), []).append(lit.strip())
            else:
                files.add(line.strip())
    return files, literals


def dart_scan(errors, verbose):
    allow_files, allow_lits = load_allow()
    found = 0
    for path in sorted(dart_files(os.path.join(APP, 'lib'))):
        rel = os.path.relpath(path, ROOT).replace(os.sep, '/')
        if is_generated(path) or rel in allow_files:
            continue
        with open(path, encoding='utf-8') as f:
            src = f.read()
        lines = src.split('\n')
        ignored = set()
        on = False
        for no, line in enumerate(lines, 1):
            if 'i18n-ignore-start' in line:
                on = True
            if on or ('i18n-ignore' in line and 'i18n-ignore-end' not in line):
                ignored.add(no)
            if 'i18n-ignore-end' in line:
                on = False
        for start, _, body in dart_literals(src):
            no = src.count('\n', 0, start) + 1
            if no in ignored or not looks_turkish(body):
                continue
            if any(a in body for a in allow_lits.get(rel, [])):
                continue
            found += 1
            errors.append(f'{rel}:{no}: Turkish text in code: {body[:80]!r}')
    return found


def main(argv):
    verbose = "--verbose" in argv
    all_errors, warnings = [], []
    for src in SOURCES:
        errors, notes = check_source(src)
        for n in notes:
            print(n)
        all_errors += errors
    en_msgs = arb_check_keys(all_errors, warnings)
    if en_msgs:
        arb_check_unused(en_msgs, warnings, all_errors)
        print(f"app: " + ", ".join(f"{loc} {len(arb_messages(arb_load(p)))}" for loc, p in arb_files().items()) + " keys")
    dart_scan(all_errors, verbose)
    for w in warnings if verbose else []:
        print("warning:", w)
    for e in all_errors:
        print("error:", e, file=sys.stderr)
    if all_errors:
        print(f"{len(all_errors)} problem(s)", file=sys.stderr)
        return 1
    print("ok")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
