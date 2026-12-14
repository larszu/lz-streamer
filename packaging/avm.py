"""Build the pinned AV2 reference tools and exercise encoder + decoder."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
src = ROOT / "target/avm-src"
build = ROOT / "target/avm-build"
dest = ROOT / "target/release"
suffix = ".exe" if os.name == "nt" else ""
dest.mkdir(parents=True, exist_ok=True)
subprocess.run([
    "cmake", "-S", src, "-B", build,
    "-DCMAKE_BUILD_TYPE=Release", "-DAVM_TARGET_CPU=generic",
    "-DBUILD_SHARED_LIBS=OFF", "-DENABLE_TESTS=OFF", "-DENABLE_DOCS=OFF",
    "-DENABLE_TOOLS=OFF", "-DENABLE_EXAMPLES=ON", "-DENABLE_WERROR=OFF",
    "-DCONFIG_WEBM_IO=0", "-DCONFIG_LIBYUV=0",
], check=True)
subprocess.run(["cmake", "--build", build, "--config", "Release", "--parallel", "4",
                "--target", "avmenc", "avmdec"], check=True)
for tool in ("avmenc", "avmdec"):
    binary, = build.rglob(tool + suffix)
    shutil.copy2(binary, dest / binary.name)
for notice in ("LICENSE", "PATENTS"):
    shutil.copy2(src / notice, dest / ("AVM-" + notice + ".txt"))

with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp)
    # This gate uses the same arguments as the offline application.
    y4m = b"YUV4MPEG2 W320 H180 F8:1 Ip A1:1 C420jpeg\n"
    for luma in (30, 60, 90):
        y4m += b"FRAME\n" + bytes([luma]) * (320 * 180) + bytes([128]) * (320 * 90)
    (path / "input.y4m").write_bytes(y4m)
    subprocess.run([dest / ("avmenc" + suffix), "--codec=av2", "--ivf", "--cpu-used=9",
                    "--threads=2", "--output=out.ivf", "input.y4m"], cwd=path, check=True, timeout=300)
    if (path / "out.ivf").read_bytes()[8:12] != b"AV02":
        raise RuntimeError("Unexpected AVM bitstream")
    subprocess.run([dest / ("avmdec" + suffix), "--codec=av2", "--i420", "--output-bit-depth=8",
                    "--output=check.yuv", "out.ivf"], cwd=path, check=True, timeout=90)
    if (path / "check.yuv").stat().st_size != 320 * 180 * 3 // 2 * 3:
        raise RuntimeError("AV2 decode failed")
    print("AV2 reference roundtrip passed")
