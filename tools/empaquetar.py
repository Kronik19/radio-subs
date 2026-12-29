#!/usr/bin/env python3
"""Empaqueta radio-subs (paquete universal, compatible con actualizadores
viejos 0.1.2/0.1.3).

Contenido exacto (el que exige la lista blanca del actualizador viejo):
  LEEME - README.txt
  radio-subs.asi                  (DLL compilada + extras de VISE pegados)
  radio-subs/actualizar.cmd
  radio-subs/actualizar.ps1
  radio-subs/config.ini
  radio-subs/en.txt
  radio-subs/es.txt
  radio-subs/estilo.ini
  radio-subs/huellas.bin
  radio-subs/version.txt

Extras (vise/radio_subs_settings.luau + vise/ui_kit/* + vise/manual/* +
vise-proxy/radio-subs-vise.asi + datos de la radio de policia: policia-textos.bin
y policia-huellas.bin) viajan como tar.gz deterministico pegado al final de
radio-subs.asi con footer [u64 LE longitud][16 bytes 'RADIOSUBSXTRAS01']. El
actualizador nuevo los extrae a mods/radio-subs/extras/, copia los datos de
policia al mod y, si detecta VISE, copia los extras (incluido el proxy a
plugins/radio-subs-vise.asi).

Uso:
  python tools/empaquetar.py --asi <ruta/radio_subs.dll> \
      --policia-textos <ruta/policia-textos.bin> \
      --policia-huellas <ruta/policia-huellas.bin> \
      --version 0.2.2-beta --out <carpeta_salida> \
      [--proxy <ruta/radio_subs_vise_proxy.dll>] \
      [--rar "%ProgramFiles%/WinRAR/Rar.exe"]
"""
from __future__ import annotations

import argparse
import gzip
import io
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MAGIC = b"RADIOSUBSXTRAS01"
CORE_FILES = [
    "actualizar.cmd",
    "actualizar.ps1",
    "config.ini",
    "en.txt",
    "es.txt",
    "estilo.ini",
    "huellas.bin",
]


def find_proxy(explicit: str | None, asi: Path) -> Path:
    candidates: list[Path] = []
    if explicit:
        candidates.append(Path(explicit))
    if os.environ.get("RADIO_SUBS_PROXY"):
        candidates.append(Path(os.environ["RADIO_SUBS_PROXY"]))
    candidates.append(asi.with_name("radio_subs_vise_proxy.dll"))
    if os.environ.get("CARGO_TARGET_DIR"):
        candidates.append(Path(os.environ["CARGO_TARGET_DIR"]) / "release" / "radio_subs_vise_proxy.dll")
    candidates.append(ROOT / "target" / "release" / "radio_subs_vise_proxy.dll")
    candidates.append(ROOT.parent / "target" / "release" / "radio_subs_vise_proxy.dll")
    candidates.append(ROOT / "vise-proxy" / "target" / "release" / "radio_subs_vise_proxy.dll")
    for candidate in candidates:
        if candidate.is_file():
            return candidate
    raise FileNotFoundError(
        "no se encontro radio_subs_vise_proxy.dll; compila vise-proxy y usa --proxy"
    )


def build_extras_tgz(proxy: Path, policia_textos: Path, policia_huellas: Path) -> bytes:
    """tar.gz deterministico con extras de VISE, guias manuales, el proxy y
    los datos de la radio de policia (huellas y textos)."""
    entries: list[tuple[str, bytes]] = []
    entries.append(("proxy/radio-subs-vise.asi", proxy.read_bytes()))
    entries.append(("scripts/radio_subs_settings.luau", (ROOT / "vise" / "radio_subs_settings.luau").read_bytes()))
    kit = ROOT / "vise" / "ui_kit"
    for p in sorted(kit.iterdir()):
        if p.is_file() and (p.name.startswith("ui_kit") and (p.suffix in (".luau", ".png"))):
            entries.append((f"scripts/lib/{p.name}", p.read_bytes()))
    manual = ROOT / "vise" / "manual"
    for p in sorted(manual.rglob("LEEME.txt")):
        rel = p.relative_to(manual).as_posix()
        entries.append((f"manual/{rel}", p.read_bytes()))
    textos = policia_textos.read_bytes()
    huellas = policia_huellas.read_bytes()
    if not textos.startswith(b"RSPOLTXT") or len(textos) < 32:
        raise ValueError(f"{policia_textos}: no es un policia-textos.bin valido (RSPOLTXT)")
    if not huellas.startswith(b"RSPOL001") or len(huellas) < 24:
        raise ValueError(f"{policia_huellas}: no es un policia-huellas.bin valido (RSPOL001)")
    entries.append(("data/policia-textos.bin", textos))
    entries.append(("data/policia-huellas.bin", huellas))
    entries.sort()

    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.GNU_FORMAT) as tf:
        for name, data in entries:
            info = tarfile.TarInfo(name)
            info.size = len(data)
            info.mtime = 0
            info.mode = 0o644
            info.uid = info.gid = 0
            info.uname = info.gname = ""
            tf.addfile(info, io.BytesIO(data))
    out = io.BytesIO()
    # mtime=0 y sin nombre de fichero en la cabecera gzip para reproducibilidad.
    with gzip.GzipFile(filename="", mode="wb", fileobj=out, mtime=0, compresslevel=9) as gz:
        gz.write(raw.getvalue())
    return out.getvalue()


def append_extras(asi: Path, payload: bytes) -> None:
    data = asi.read_bytes()
    # Evita duplicar si se reconstruye sobre un binario ya empaquetado.
    if len(data) >= 24 and data[-16:] == MAGIC:
        length = int.from_bytes(data[-24:-16], "little")
        data = data[: len(data) - 24 - length]
    out = data + payload + len(payload).to_bytes(8, "little") + MAGIC
    asi.write_bytes(out)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--asi", required=True)
    ap.add_argument("--proxy", default=None, help="radio_subs_vise_proxy.dll (default: auto)")
    ap.add_argument("--policia-textos", required=True, help="policia-textos.bin (catalogo ES/EN de la policia)")
    ap.add_argument("--policia-huellas", required=True, help="policia-huellas.bin (indice de huellas de la policia)")
    ap.add_argument("--version", required=True, help="e.g. 0.2.2-beta")
    ap.add_argument("--out", required=True)
    ap.add_argument("--rar", default=str(Path(os.environ.get("ProgramFiles", "")) / "WinRAR" / "Rar.exe"))
    args = ap.parse_args()

    version = args.version.lstrip("v")
    tag = "v" + version
    out_dir = Path(args.out).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    stage = Path(tempfile.mkdtemp(prefix="radio-subs-pkg-", dir=str(out_dir)))
    try:
        (stage / "radio-subs").mkdir()
        proxy = find_proxy(args.proxy, Path(args.asi))
        payload = build_extras_tgz(proxy, Path(args.policia_textos), Path(args.policia_huellas))
        asi = stage / "radio-subs.asi"
        shutil.copyfile(args.asi, asi)
        append_extras(asi, payload)
        for name in CORE_FILES:
            shutil.copyfile(ROOT / "datos" / name, stage / "radio-subs" / name)
        (stage / "radio-subs" / "version.txt").write_text(tag, encoding="ascii", newline="")
        leeme = (ROOT / "paquete" / "LEEME - README.txt").read_text(encoding="utf-8")
        leeme = leeme.replace("@VERSION@", version).replace("@TAG@", tag)
        (stage / "LEEME - README.txt").write_text(leeme, encoding="utf-8", newline="\r\n")
        # Normaliza marcas de tiempo para que el rar sea reproducible.
        opts = [
            "a", "-r", "-idq", "-ts1",
            "-ac", "-cl", "-c-", "-ep1",
            str(out_dir / f"radio-subs-{version}.rar"), "*",
        ]
        # Rar no admite -ep1 con lista '*'; ejecuta desde stage.
        try:
            subprocess.run([args.rar, "a", "-r", "-idq", "-m5", "-ts1", str(out_dir / f"radio-subs-{version}.rar"), "*"], cwd=stage, check=True)
        except FileNotFoundError:
            print("ERROR: no se encontro Rar.exe; usa --rar", file=sys.stderr)
            return 2
        # Verifica inventario exacto que acepta el actualizador viejo.
        expected = sorted([
            "LEEME - README.txt", "radio-subs.asi", "radio-subs",
            *(f"radio-subs/{n}" for n in CORE_FILES + ["version.txt"]),
        ])
        real = []
        for p in stage.rglob("*"):
            rel = p.relative_to(stage).as_posix()
            real.append(rel)
        real.sort()
        expected.sort()
        if real != expected:
            print("ERROR: inventario inesperado", set(real) ^ set(expected), file=sys.stderr)
            return 1
        print(f"OK {out_dir / f'radio-subs-{version}.rar'} ({payload.__len__()} bytes de extras)")
        return 0
    finally:
        shutil.rmtree(stage, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
