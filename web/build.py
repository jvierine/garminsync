"""Build clean sideloads, without reading the desktop runner's activity history."""

import os, sys, shutil, tempfile, subprocess
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
TILES = HERE.parent / "tiles"
sys.path.insert(0, str(TILES))
from build import signing_key, STATE

MODELS = {
    "fr165": 390,
    "fr165m": 390,
    "fr265": 416,
    "fr265s": 360,
    "fr57042mm": 390,
    "fr57047mm": 454,
    "fr965": 454,
    "fr970": 454,
    "venu3": 454,
    "venu3s": 390,
    "vivoactive5": 390,
    "vivoactive6": 390,
}


def build(model):
    width = MODELS[model]
    touch = not model.startswith("fr")
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp)
        shutil.copy(TILES / "monkey.jungle", out)
        manifest = (
            (TILES / "manifest.xml")
            .read_text()
            .replace("fr165", model)
            .replace(
                "ae1821b96ae14293a03715632941df81", "5e8ad5ab92144269b943796b444df30c"
            )
            .replace('entry="TileRun"', 'entry="CloudRun"')
            .replace(
                "<iq:permissions>",
                '<iq:permissions><iq:uses-permission id="Communications"/>',
            )
        )
        (out / "manifest.xml").write_text(manifest)
        res = out / "resources"
        res.mkdir()
        (res / "strings.xml").write_text(
            '<strings><string id="AppName">Tile Run Sync</string></strings>'
        )
        (res / "drawables.xml").write_text(
            '<drawables><bitmap id="LauncherIcon" filename="icon.png"/></drawables>'
        )
        icon = Image.new("RGB", (54, 54), "#061116")
        for x in (7, 29):
            for y in (7, 29):
                ImageDraw.Draw(icon).rounded_rectangle(
                    (x, y, x + 17, y + 17),
                    3,
                    fill="#ffb731" if x + y == 36 else "#20c7af",
                )
        icon.save(res / "icon.png")
        src = out / "source"
        src.mkdir()
        cloud = (HERE / "watch/Cloud.mc").read_text()
        base = (TILES / "source/TileRun.mc").read_text()
        if touch:
            (src / "Touch.mc").write_text(
                (HERE / "watch/Touch.mc")
                .read_text()
                .replace("SCREEN_MID", str(width // 2))
            )
            cloud = cloud.replace("START retries", "Tap to retry")
            base = (
                base.replace("START to run", "Tap top to run")
                .replace("START resumes", "Top resumes")
                .replace("BACK saves", "Hold to save")
                .replace("BACK swaps target", "Tap low for target")
            )
        else:
            cloud = cloud.replace("new CloudKeys", "new Keys")
        base = base.replace('"BACK to exit"', "phase").replace(
            "var saved=false", 'var phase="Connecting"; var saved=false'
        )
        cloud = cloud.replace('phase="Connecting",', "")
        base = base.replace("195,cy,", f"{width // 2},cy*{width}/390,").replace(
            "=195-", f"={width // 2}-"
        )
        top = 82 * width // 390
        bottom = 319 * width // 390
        for old, new in [
            ("390,237", f"{width},{bottom - top}"),
            ("0,82,", f"0,{top},"),
            ("390,82", f"{width},{top}"),
            (">390", f">{width}"),
            (">=390", f">={width}"),
            (">319", f">{bottom}"),
            (">=319", f">={bottom}"),
            ("<70", f"<{top - 12}"),
            ("<=70", f"<={top - 12}"),
            (":width=>454", f":width=>{width + 64}"),
            ("left<454", f"left<{width + 64}"),
            ("313", str(bottom - top + 76)),
            ("oy-38", f"oy-{top - 44}"),
            ("cacheY-38", f"cacheY-{top - 44}"),
            ("cacheY+38", f"cacheY+{top - 44}"),
        ]:
            base = base.replace(old, new)
        (src / "TileRun.mc").write_text(base)
        (src / "Cloud.mc").write_text(cloud)
        fd = os.memfd_create("sign")
        try:
            os.write(fd, key)
            os.lseek(fd, 0, 0)
            subprocess.run(
                [
                    STATE / "sdk/bin/monkeyc",
                    "-f",
                    "monkey.jungle",
                    "-d",
                    model,
                    "-r",
                    "-y",
                    f"/proc/self/fd/{fd}",
                    "-o",
                    "TRSYNC.PRG",
                ],
                cwd=tmp,
                env=dict(
                    os.environ, PATH=str(STATE / "jre/bin") + ":" + os.environ["PATH"]
                ),
                pass_fds=(fd,),
                check=True,
            )
        finally:
            os.close(fd)
        dest = HERE / "downloads" / model
        dest.mkdir(exist_ok=True, parents=True)
        shutil.copy(out / "TRSYNC.PRG", dest)


if __name__ == "__main__":
    key = signing_key(STATE)
    with ThreadPoolExecutor(3) as pool:
        list(pool.map(build, sys.argv[1:] or MODELS))
