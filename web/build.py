"""Build clean sideloads, without reading the desktop runner's activity history."""

import json, os, sys, shutil, tempfile, subprocess
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
TILES = HERE.parent / "tiles"
sys.path.insert(0, str(TILES))
from build import signing_key, STATE

MIP_RUNNERS = {
    "vivoactive4": 260,
    "fr55": 208,
    "fr945": 240,
    "fr645m": 240,
    "fenix6": 260,
    "fenix6s": 240,
    "fenix6pro": 260,
    "fenix6spro": 240,
    "fenix6xpro": 280,
}
RUN_ONLY = (MIP_RUNNERS.keys() - {"fr645m"}) | {"fr170", "fr170m"}
MODELS = {
    **MIP_RUNNERS,
    "fr170": 390,
    "fr170m": 390,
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


PRODUCTS = {
    "run": (
        "Tile Run",
        "TILERUN",
        "CloudRun",
        "watch-app",
        "ae1821b96ae14293a03715632941df81",
    ),
    "ski": (
        "Skimo",
        "SKIMO",
        "CloudRun",
        "watch-app",
        "a8fc61de32c8477090731a31d873159e",
    ),
    "mountain": (
        "Mountain Run",
        "MTNRUN",
        "CloudRun",
        "watch-app",
        "f9c6b7bcbd9244798a77484fd780492b",
    ),
    "face": (
        "Pikos Time",
        "PIKOTIME",
        "PikosFace",
        "watchface",
        "75db913a0cb94430860dbe82c09017d8",
    ),
    "field": (
        "Vertical Rate",
        "VERTICAL",
        "PikosField",
        "datafield",
        "79e6c448526e452a9586ab1e4bf71399",
    ),
}


# Variants share an ID so installing another preset replaces its predecessor.
for variant, original, filename in [
    ("face12", "face", "PIKO12"),
    ("field10", "field", "VERT10"),
]:
    name, _, entry, kind, app_id = PRODUCTS[original]
    PRODUCTS[variant] = (name, filename, entry, kind, app_id)


def build(job, *, key, simulator=None, project=None):
    product, model = job
    title, binary, entry, kind, uuid = PRODUCTS[product]
    if simulator:
        # Keep scripted sensor inputs, mock storage and binaries isolated.
        assert product in ("run", "ski", "mountain") and model in MODELS
        uuid = "cafecafe" + uuid[8:]
    width = MODELS[model]
    touch = not model.startswith(("fr", "fenix"))
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp)
        shutil.copy(TILES / "monkey.jungle", out)
        manifest = (
            (TILES / "manifest.xml")
            .read_text()
            .replace("fr165", model)
            .replace("ae1821b96ae14293a03715632941df81", uuid)
            .replace('entry="TileRun"', 'entry="CloudRun"')
            .replace(
                "<iq:permissions>",
                '<iq:permissions><iq:uses-permission id="Communications"/>',
            )
        )
        manifest = manifest.replace("CloudRun", entry).replace("watch-app", kind)
        if kind != "watch-app":
            manifest = (
                manifest.split("<iq:permissions>")[0]
                + "<iq:permissions/>"
                + manifest.split("</iq:permissions>")[1]
            )
        if model in MIP_RUNNERS or project:
            # Store exports share a single manifest across all models.
            minimum = "3.2.0" if project or model == "fr645m" else "3.3.0"
            manifest = manifest.replace('minSdkVersion="4.2.0"', f'minSdkVersion="{minimum}"')
        (out / "manifest.xml").write_text(manifest)
        res = out / "resources"
        res.mkdir()
        (res / "strings.xml").write_text(
            f'<strings><string id="AppName">{title}</string></strings>'
        )
        drawables = '<bitmap id="LauncherIcon" filename="icon.png"/>'
        if product in ("ski", "mountain"):
            # Computer Modern math from LaTeX: \boldmath \(v_{pk}=\).
            # Scale once per watch model, keeping the numeric readout dynamic.
            with Image.open(HERE / "watch/peak.png") as mask:
                w = round(86 * width / 390)
                mask = mask.resize(
                    (w, round(w * mask.height / mask.width)), Image.Resampling.LANCZOS
                )
                glyph = Image.composite(
                    Image.new("RGB", mask.size, "white"),
                    Image.new("RGB", mask.size, "#001010"),
                    mask,
                )
                glyph.putalpha(mask.point(lambda ink: 255 if ink else 0))
                glyph.save(res / "peak.png")
            drawables += '<bitmap id="PeakSpeed" filename="peak.png"/>'
        (res / "drawables.xml").write_text(f"<drawables>{drawables}</drawables>")
        icon = Image.new("RGB", (54, 54), "#061116")
        for x in (7, 29):
            for y in (7, 29):
                ImageDraw.Draw(icon).rounded_rectangle(
                    (x, y, x + 17, y + 17),
                    3,
                    fill="#ffb731" if x + y == 36 else "#20c7af",
                )
        if product != "run":
            d = ImageDraw.Draw(icon)
            d.rectangle((0, 0, 54, 54), fill="#061116")
            d.line(
                [(5, 42), (23, 11), (35, 31), (42, 21), (50, 42)],
                fill="#64ebcf" if product in ("ski", "face") else "#ffbf42",
                width=5,
            )
            d.text((21, 33), title[0], fill="white")
        if model in MIP_RUNNERS:
            icon = icon.resize((35, 35) if model == "fr55" else (40, 40))
        icon.save(res / "icon.png")
        src = out / "source"
        src.mkdir()
        cloud = (HERE / "watch/Cloud.mc").read_text()
        profile = Path.home() / ".Garmin/ConnectIQ/Devices" / model / "simulator.json"
        device = json.loads(profile.read_text())
        display = device["display"]
        bounds = display["location"]
        if display["shape"] != "round" or bounds["width"] != width or bounds["height"] != width:
            raise ValueError(f"{model}: unexpected simulator display geometry")
        capacity = device["appStorageCapacity"]
        cloud = cloud.replace("PROFILE_LIMIT", str(capacity)).replace(
            "PROFILE_NAME", model
        )
        base = (TILES / "source/TileRun.mc").read_text()
        if model in MIP_RUNNERS:
            if capacity <= 262144:
                base = base.replace("const PAN_PAD=32;", "const PAN_PAD=8;")
            # CIQ 3 uses the original bitmap constructor. Keep the
            # offscreen palette within the physical display's colour count.
            palette = (
                "[0x000000,0x0000ff,0x00ff00,0x00ffff,0xff0000,0xff00ff,0xffff00,0xffffff]"
                if model == "fr55" else
                "[0x000000,0x000055,0x005555,0x0055aa,0x555555,0xaaaaaa,0xffffff,0x55ffff,"
                "0x55aaaa,0x00ffaa,0xffff00,0xffaa00,0xff5500,0x005500,0x00aaaa,0x5555aa]"
            )
            # Antialiased contour labels require a native buffer on the 645 Music.
            colors = "" if product in ("ski", "mountain") else ",:palette=>" + palette
            base = base.replace(
                "G.createBufferedBitmap({:width=>bufferWidth,:height=>bufferHeight}).get()",
                "new G.BufferedBitmap({:width=>bufferWidth,:height=>bufferHeight"
                + colors + "})",
            )
            for old, new in [
                ("0x061116", "0x000055"), ("0x102433", "0x005555"),
                ("0x003a26", "0x005500"), ("0xffdf30", "0xffff00"),
                ("0xffad23", "0xffaa00"), ("0x55ff98", "0x55ffaa"),
                ("0x17252c", "0x000000"), ("0x124470", "0x000055"),
            ]:
                cloud = cloud.replace(old, new)
                base = base.replace(old, new)
            if model == "fr55":
                for old, new in [
                    ("0x000055", "0x0000ff"), ("0x005555", "0x0000ff"),
                    ("0x005500", "0x000000"), ("0x55ffaa", "0x00ff00"),
                    ("0xffaa00", "0xffff00"), ("0x96d9ff", "0xffffff"),
                    ("0x60f6d1", "0x00ffff"), ("0x9caeb6", "0xffffff"),
                    ("0x008aff", "0x0000ff"), ("0x1c3c35", "0x000000"),
                    ("0x707887", "0x00ffff"), ("0xa3b5c2", "0xffffff"),
                ]:
                    cloud = cloud.replace(old, new)
                    base = base.replace(old, new)
        if touch:
            (src / "Touch.mc").write_text(
                (HERE / "watch/Touch.mc")
                .read_text()
                .replace("SCREEN_MID", str(width // 2))
            )
            cloud = cloud.replace("START to run", "Tap top to run").replace("START retries", "Tap to retry").replace(
                "START offline", "Tap offline"
            )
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
        if kind != "watch-app":
            (src / "Touch.mc").unlink(missing_ok=True)
            component = "Face.mc" if kind == "watchface" else "Vertical.mc"
            code = (HERE / "watch" / component).read_text()
            if product == "face12":
                code = code.replace(
                    't.hour.format("%02d")', "((t.hour+11)%12+1).toString()"
                ).replace(
                    'd.day_of_week+" "',
                    '(t.hour<12 ? "AM  " : "PM  ")+d.day_of_week+" "',
                )
            if product == "field10":
                code = code.replace(">30000", ">10000")
            (src / component).write_text(code)
        else:
            if product != "run":
                sport = "ALPINE_SKIING" if product == "ski" else "RUNNING"
                sub = "BACKCOUNTRY" if product == "ski" else "TRAIL"
                url = "skimo" if product == "ski" else "mountainrun"
                cloud = (
                    cloud.replace("new CloudMap()", "new Alpine()")
                    .replace('sport="run"', f'sport="{product}"')
                    .replace('"Tile Run"', f'"{title}"')
                    .replace('"pikos.org/tilerun"', f'"pikos.org/{url}"')
                )
                base = base.replace(
                    ':name=>"Tile Run",:sport=>Activity.SPORT_RUNNING',
                    f':name=>"{title}",:sport=>Activity.SPORT_{sport},:subSport=>Activity.SUB_SPORT_{sub}',
                )
                base = base.replace(
                    "pending=[]; data=null;", "pending=[]; data=null; shade=null;"
                ).replace("var canvas,", "var shade,canvas,")
                base = base.replace(
                    "data=loadTile(tile[0]);",
                    "if (!paint(pen,tile,span)) { break; } budget-=340; data=loadTile(tile[0]);",
                )
                base = base.replace(
                    "    function vectors(",
                    "    function paint(dc,t,s) {return true;}\n    function vectors(",
                )
                base = base.replace(
                    "if (polygon!=null) { pen.fillPolygon",
                    "if (polygon!=null && !hasLayer()) { pen.fillPolygon",
                ).replace(
                    "    function paint(",
                    "    function hasLayer(){return false;}\n    function paint(",
                )
                alpine = (
                    (HERE / "watch/Alpine.mc")
                    .read_text()
                    .replace("var shade=null,shadePos", "var shadePos")
                )
                if touch:
                    alpine = (
                        alpine.replace("BACK page", "Tap low")
                        .replace("BACK saves", "Hold saves")
                        .replace("BACK exits", "Tap exits")
                        .replace('"START"', '"Tap top"')
                    )
                (src / "Alpine.mc").write_text(alpine)
            (src / "TileRun.mc").write_text(base)
            (src / "Cloud.mc").write_text(cloud)
            shutil.copy(HERE / "watch/World.mc",src)
        if simulator:
            simulator(src)
        if project:
            shutil.copytree(src, project / model)
            if model == "fr165":
                shutil.copytree(res, project / "resources")
                products = "".join(f'<iq:product id="{m}"/>' for m in MODELS)
                (project / "manifest.xml").write_text(
                    manifest.replace('<iq:product id="fr165"/>', products)
                    .replace('<iq:application ', '<iq:application version="1.0.0" ')
                )
            return
        compile_app(tmp, key, "TILERUN.PRG", "-d", model, "-r")
        dest = (
            STATE / "simulator-captures" if simulator else HERE / "downloads"
        ) / model
        dest.mkdir(exist_ok=True, parents=True)
        shutil.copy(out / "TILERUN.PRG", dest / (binary + ".PRG"))


def compile_app(tmp, key, output, *flags):
    fd = os.memfd_create("sign")
    try:
        os.write(fd, key)
        os.lseek(fd, 0, 0)
        subprocess.run(
            [
                STATE / "sdk/bin/monkeyc",
                "-f",
                "monkey.jungle",
                *flags,
                "-y",
                f"/proc/self/fd/{fd}",
                "-o",
                output,
            ],
            cwd=tmp,
            env=dict(
                os.environ,
                PATH=str(STATE / "jre/bin") + ":" + os.environ["PATH"],
                JAVA_TOOL_OPTIONS=os.environ.get("JAVA_TOOL_OPTIONS", "") + " -Djava.awt.headless=true",
            ),
            pass_fds=(fd,),
            check=True,
        )
    finally:
        os.close(fd)


def export_store(destination, key):
    destination = destination.resolve()
    destination.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        project = Path(tmp)
        jungle = ["project.manifest = manifest.xml", "base.resourcePath = resources"]
        for model in MODELS:
            build(("run", model), key=key, project=project)
            jungle.append(f"{model}.sourcePath = {model}")
        (project / "monkey.jungle").write_text("\n".join(jungle) + "\n")
        compile_app(tmp, key, "TileRun.iq", "-e")
        shutil.copy(project / "TileRun.iq", destination)


if __name__ == "__main__":
    key = signing_key(STATE)
    if sys.argv[1:2] == ["--store"]:
        export_store(Path(sys.argv[2]), key)
        sys.exit(0)
    with ThreadPoolExecutor(3) as pool:
        list(
            pool.map(
                lambda job: build(job, key=key),
                [
                    (p, m)
                    for p in os.environ.get("PRODUCTS", ",".join(PRODUCTS)).split(",")
                    for m in (sys.argv[1:] or MODELS)
                    if (m not in RUN_ONLY or p == "run")
                    and (m != "fr645m" or p in ("run", "ski", "mountain"))
                ],
            )
        )
