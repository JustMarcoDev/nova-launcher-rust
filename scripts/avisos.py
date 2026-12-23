"""Genera AVISOS-DE-TERCEROS.txt con las licencias de las bibliotecas que van dentro del programa.

Uso, desde la raíz del repositorio y después de compilar:  python scripts/avisos.py
"""
import json, pathlib, re, subprocess, sys

RAIZ = pathlib.Path(__file__).resolve().parent.parent
meta = json.loads(subprocess.run(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--offline", "--filter-platform", "x86_64-pc-windows-msvc"],
    cwd=RAIZ, check=True, capture_output=True).stdout)
paq = {p["id"]: p for p in meta["packages"]}
nodos = {n["id"]: n for n in meta["resolve"]["nodes"]}

# solo lo que acaba en el .exe: se siguen las dependencias normales, no las de compilar ni las de pruebas
van, cola = set(), [i for i in meta["workspace_members"]]
while cola:
    i = cola.pop()
    if i in van:
        continue
    van.add(i)
    cola += [d["pkg"] for d in nodos[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
terceros = sorted((paq[i] for i in van if i not in meta["workspace_members"]), key=lambda p: (p["name"], p["version"]))

textos, sin_texto = {}, []
for p in terceros:
    d = pathlib.Path(p["manifest_path"]).parent
    fs = sorted(f for f in d.iterdir() if f.is_file() and re.match(r"(?i)(un)?licen[cs]e|copying|notice|copyright", f.name))
    if not fs:
        sin_texto.append(p)
    for f in fs:
        t = f.read_text("utf-8", "replace").replace("\r\n", "\n").strip()
        # el mismo texto con otros espacios cuenta como el mismo
        textos.setdefault(re.sub(r"\s+", " ", t), [t, []])[1].append(f'{p["name"]} {p["version"]}')

L = "=" * 72
o = ["AVISOS DE LICENCIAS DE TERCEROS - Nova Launcher Rust", "",
     "El programa incluye las siguientes bibliotecas, cada una con su propia licencia.",
     "Minecraft, Java (Eclipse Temurin), los cargadores y los mods no se incluyen: se descargan de sus servidores al usarlos.", ""]
o += [f'{p["name"]} {p["version"]}  -  {p["license"] or "ver su texto"}  -  {p["repository"] or ""}'.rstrip(" -") for p in terceros]
for t, de in sorted(textos.values(), key=lambda x: (-len(x[1]), x[1][0])):
    o += ["", L, "Se aplica a: " + ", ".join(sorted(set(de))), L, t]
(RAIZ / "AVISOS-DE-TERCEROS.txt").write_text("\n".join(o) + "\n", "utf-8", newline="\n")
print(len(terceros), "bibliotecas,", len(textos), "textos; sin archivo de licencia:", ", ".join(p["name"] + " (" + str(p["license"]) + ")" for p in sin_texto) or "ninguna", file=sys.stderr)
print(sorted({p["license"] or "?" for p in terceros}), file=sys.stderr)
