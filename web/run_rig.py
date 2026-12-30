"""Run the production Tile Run views and delegates in Garmin's Linux simulator."""

import argparse
import base64
import contextlib
import fcntl
import html
import json
import os
import re
import runpy
import shutil
import subprocess as sp
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image, ImageChops, ImageGrab

HERE = Path(__file__).resolve().parent
builder = runpy.run_path(str(HERE / "build.py"))
STATE = builder["STATE"]
MODELS = builder["MODELS"]
from tracks import degrees

STAGES = ["pair", "ready", "large", "mini", "paused", "saved", "synced"]


def inject(src, model, manual=False):
    touch = not model.startswith(("fr", "fenix"))
    test = (HERE / "watch/RunTest.mc").read_text()
    if os.environ.get("TEST_NO_ROADS") == "1":
        # Simulate a real rejected road write with no storage left.
        test = test.replace("screen.roads=true;", """
            screen.used=262144;
            screen.handle(200,{"status"=>"roads","rows"=>[[0,"AA=="]],"more"=>false});
            check(screen.tilesFallback() && screen.canvas==null,"storage fallback");
        """).replace('check(!screen.autoFit', 'check(screen.canvas==null,"no map buffer");check(!screen.autoFit')
    early = os.environ.get("TEST_EARLY_START") == "1" and not manual
    test = test.replace("EARLY_START", str(early).lower())
    if manual:
        # Keep the seed, then leave START/BACK and touch gestures to the tester.
        test = (
            test[: test.index("        case 2:")]
            + """
        default:
            if (screen.session!=null && screen.session.isRecording()) {
                var offset=(step-2)%80;
                if (offset>40) {offset=80-offset;}
                var metres=106.0/4;
                distance.elapsedDistance+=metres;
                screen.updatePosition(route[offset],step*5000);
                step++;
            }
            Ui.requestUpdate();
            return;
        }
        Ui.requestUpdate();
        System.println("SCREEN "+name);
        step++;
    }
    var route=ROUTE;
"""
        )
        points = [degrees(72392 + 47.5 + i / 4, 29624 + 48.5) for i in range(41)]
        test = test.replace(
            "ROUTE",
            "[" + ",".join(f"[{ll[0]:.11f}d,{ll[1]:.11f}d]" for ll in points) + "]",
        )
    for i, x in enumerate([47.5, 48.01, 48.5, 56.5, 57.5]):
        ll = degrees(72392 + x, 29624 + 48.5)
        test = test.replace("P" + str(i), f"[{ll[0]:.11f}d,{ll[1]:.11f}d]")
    # Use the production unpacker so each row occupies real heap space.
    packed = bytearray(1170)
    for bit in [48 * 96 + 47, 96 * 96 + 6 * 12 + 5]:
        packed[bit // 8] |= 1 << (bit % 8)
    test = test.replace("PACKED", base64.b64encode(packed).decode())
    lines = bytes(
        [
            6,
            4,
            0,
            128,
            90,
            129,
            180,
            108,
            255,
            128,
            8,
            3,
            84,
            0,
            100,
            120,
            84,
            255,
            5,
            2,
            0,
            32,
            255,
            220,
        ]
    )
    test = test.replace(
        "ROAD", base64.b64encode(len(lines).to_bytes(2, "big") + lines).decode()
    ).replace("TOUCH", str(touch).lower())
    p = src / "Cloud.mc"
    text = p.read_text()
    delegate = "CloudKeys" if touch else "Keys"
    key = "return [screen,new " + delegate + "(screen)];"
    assert key in text
    text = text.replace(
        key, "buttons=new " + delegate + "(screen);begin();return [screen,buttons];"
    ).replace(
        "class CloudRun extends TileRun {", "class CloudRun extends TileRun {\n" + test
    )
    text = text.replace(
        'token=Store.getValue("token");', "Store.clearValues();token=null;"
    ).replace("timer.start(method(:measure),75,false);", "")
    start = text.index("    function send(")
    text = (
        text[:start]
        + """    function send(op,args) {System.println("FAIL unexpected network call "+op);}
"""
        + text[text.index("    function sync()", start) :]
    )
    p.write_text(
        text
        + """
class TestEvent {
    var value;
    function initialize(v){value=v;}
    function getKey(){return value;}
    function getDirection(){return value;}
    function getCoordinates(){return [100,value];}
}
class Distance {var elapsedDistance=0.0;}
var distance=new Distance();
"""
    )
    p = src / "TileRun.mc"
    p.write_text(p.read_text().replace("Activity.getActivityInfo()", "distance"))


def compile_test(model, key, manual=False):
    builder["build"](
        ("run", model), key=key, simulator=lambda src: inject(src, model, manual)
    )


@contextlib.contextmanager
def simulator(folder):
    if (
        sp.run(["pgrep", "-x", "simulator"], check=False, stdout=sp.DEVNULL).returncode
        == 0
    ):
        raise RuntimeError("Close the existing Connect IQ simulator first")
    with contextlib.ExitStack() as stack:
        log = stack.enter_context((folder / "simulator.log").open("wb"))

        def launch(cmd, env=None, pass_fds=()):
            p = sp.Popen(cmd, env=env, pass_fds=pass_fds, stdout=log, stderr=log)
            stack.callback(p.wait)
            stack.callback(p.terminate)
            return p

        read, write = os.pipe()
        launch(
            [
                shutil.which("Xvfb") or STATE / "usr/bin/Xvfb",
                "-displayfd",
                str(write),
                "-screen",
                "0",
                "1650x1800x24",
                "-nolisten",
                "tcp",
            ],
            pass_fds=(write,),
        )
        os.close(write)
        with os.fdopen(read) as f:
            display = ":" + str(int(f.readline()))
        env = dict(
            os.environ,
            DISPLAY=display,
            GDK_BACKEND="x11",
            LIBGL_ALWAYS_SOFTWARE="1",
            WEBKIT_DISABLE_DMABUF_RENDERER="1",
            PATH=str(STATE / "jre/bin") + ":" + os.environ["PATH"],
        )
        env.pop("WAYLAND_DISPLAY", None)
        sim = launch([STATE / "sdk/bin/simulator"], env=env)
        time.sleep(4)
        if sim.poll() is not None:
            raise RuntimeError("Simulator failed to start")
        yield env


def capture(env, folder, name, box, size):
    location = json.loads(
        (
            Path.home() / ".Garmin/ConnectIQ/Devices" / folder.name / "simulator.json"
        ).read_text()
    )["display"]["location"]
    pic = ImageGrab.grab(xdisplay=env["DISPLAY"]).convert("RGB")
    if box is None:
        # Some simulator profiles quantize 0x061116 to RGB565 (0,16,16).
        def background(color):
            diff = ImageChops.difference(pic, Image.new("RGB", pic.size, color))
            r, g, b = diff.split()
            return ImageChops.lighter(r, ImageChops.lighter(g, b)).point(
                lambda c: 255 if c == 0 else 0
            )

        mask = max(
            (background("#0000ff"),) if folder.name == "fr55"
            else (background("#000055"),) if folder.name in builder["MIP_RUNNERS"]
            else (background("#061116"), background("#001010")),
            key=lambda m: m.histogram()[255],
        )
        box = mask.getbbox()
        if box:
            # Simulator skins may overlap the outside few pixels of the dial.
            x, y, right, bottom = box
            scale = round((bottom - y) / size)
            if (
                scale not in (1, 2)
                or abs(right - x - size * scale) > 30
                or abs(bottom - y - size * scale) > 30
            ):
                box = None
            else:
                w = size * scale
                left = location["x"] * scale
                top = (y + bottom - w) // 2
                box = (left, top, left + w, top + w)
        if not box:
            pic.save(folder / "diagnostic.png")
            raise RuntimeError(f"Cannot locate {size}px display: {box}")
    pic.crop(box).resize((size, size), Image.Resampling.LANCZOS).save(
        folder / (name + ".png")
    )
    return box


class LaunchTimeout(RuntimeError):
    """The simulator did not start the fixture."""


def run(model, out, env):
    folder = out / model
    folder.mkdir(exist_ok=True)
    cmd = [
        STATE / "sdk/bin/monkeydo",
        STATE / "simulator-captures" / model / "TILERUN.PRG",
        model,
    ]
    log = folder / "run.log"
    seen = []
    box = None
    with log.open("w") as f, log.open() as stream:
        p = sp.Popen(cmd, env=env, stdout=f, stderr=sp.STDOUT, start_new_session=True)
        try:
            started = time.monotonic()
            deadline = started + 55
            while p.poll() is None:
                if not seen and time.monotonic() - started > 25:
                    raise LaunchTimeout("Timed out before the first screen")
                if time.monotonic() > deadline:
                    raise RuntimeError("Simulator timed out")
                line = stream.readline()
                if not line:
                    time.sleep(0.04)
                    continue
                if line.startswith("SHOT "):
                    _, name, _ram = line.split()
                    time.sleep(0.65)
                    box = capture(env, folder, name, box, MODELS[model])
                    seen.append(name)
                if line.startswith("FAIL "):
                    raise RuntimeError(line.strip())
                if "Encountered an app crash" in line:
                    raise RuntimeError("App crashed")
        finally:
            if p.poll() is None:
                import signal

                os.killpg(p.pid, signal.SIGTERM)
                p.wait()
    text = log.read_text()
    if p.returncode or "COMPLETE" not in text or seen != STAGES or "FAIL" in text:
        raise RuntimeError("See run.log")
    return text.count("PASS ")


NAMES = {
    "pair": "Link",
    "ready": "Finding GPS" if os.environ.get("TEST_EARLY_START") == "1" else "Ready",
    "large": "Tiles",
    "mini": "Tileinhos",
    "paused": "Paused",
    "saved": "Saved",
    "synced": "Synced",
}


def check_catalog():
    """Fail a full run if a watch can be selected but cannot be tested, or vice versa."""
    page = (HERE / "index.html").read_text().replace(
        "<!--run-models-->", (HERE / "run-models.html").read_text()
    )
    menu = page.split('<select id="model">', 1)[1].split("</select>", 1)[0]
    watches = set(re.findall(r'<option value="([^"]+)"', menu))
    mismatch = watches.symmetric_difference(MODELS)
    if mismatch:
        raise RuntimeError("Tile Run menu and simulator differ for " + ", ".join(sorted(mismatch)))


def check_target(frame, stage):
    # The green recording header alone cannot distinguish the two target views.
    # Ignore the bezel and text. Eight-colour and MIP screens quantize the hues.
    size = frame.width
    center = frame.crop((size // 6, size // 4, 5 * size // 6, 3 * size // 4))
    colors = center.getcolors(center.width * center.height)
    pixels = sum(
        count for count, (red, green, blue) in colors
        if red > 220 and blue < 120 and (green < 130 if stage == "large" else green >= 155)
    )
    if pixels < 30:
        raise RuntimeError("Missing target colour on " + stage)


def check_frames(folder):
    # Distinguish a real render from a stale launcher, black screen or crash.
    for stage, color in zip(
        STAGES,
        ["#ffff00", "#0000ff", "#00ff00", "#00ff00", "#ffff00", "#ffff00", "#00ff00"]
        if folder.name == "fr55"
        else ["#ffff00", "#005555", "#005500", "#005500", "#ffaa00", "#ffff00", "#55ffaa"]
        if folder.name in builder["MIP_RUNNERS"]
        else ["#ffdf30", "#102433", "#003a26", "#003a26", "#ffad23", "#ffdf30", "#55ff98"],
    ):
        if stage == "ready" and os.environ.get("TEST_EARLY_START") == "1":
            color = "#00ff00" if folder.name == "fr55" else "#005500" if folder.name in builder["MIP_RUNNERS"] else "#003a26"
        with Image.open(folder / (stage + ".png")) as frame:
            if frame.size != (MODELS[folder.name],) * 2:
                raise RuntimeError("Wrong screen size")
            diff = ImageChops.difference(frame, Image.new("RGB", frame.size, color))
            r, g, b = diff.split()
            if (
                sum(ImageChops.lighter(r, ImageChops.lighter(g, b)).histogram()[:24])
                < 12
            ):
                raise RuntimeError("Missing screen colour on " + stage)
            if stage in ("large", "mini"):
                check_target(frame, stage)
            if stage == "saved":
                previous = frame.copy()
            if (
                stage == "synced"
                and not ImageChops.difference(previous, frame).getbbox()
            ):
                raise RuntimeError("Sync status did not change")


def report(out, results):
    cards = []
    for model, result in results.items():
        folder = out / model
        passed = result.startswith("PASS")
        ok = "ok" if passed else "fail"
        input_type = "Buttons" if model.startswith(("fr", "fenix")) else "Touch"
        body = ""
        log = ""
        if (folder / "run.log").exists():
            log = (folder / "run.log").read_text()
        if (folder / "launch-timeout.log").exists():
            body = "<p>Retried after a simulator startup timeout.</p>"
            log = "Startup timeout\n" + (folder / "launch-timeout.log").read_text() + "\nRetry\n" + log
        if passed:
            for stage in STAGES:
                data = base64.b64encode(
                    (folder / (stage + ".png")).read_bytes()
                ).decode()
                hidden = "" if stage == "large" else " hidden"
                body += f'<img data-phase="{stage}" alt="{model} · {NAMES[stage]}" src="data:image/png;base64,{data}"{hidden}>'
        cards.append(
            f'<article><h2>{model.upper()}<small class="{ok}">{html.escape(result)}</small></h2><p>{MODELS[model]} px · {input_type}</p>{body}<details><summary>Test log</summary><pre>{html.escape(log)}</pre></details></article>'
        )
    buttons = "".join(
        f'<button data-stage="{s}" aria-pressed="{str(s == "large").lower()}">{title}</button>'
        for s, title in NAMES.items()
    )
    n = sum(v.startswith("PASS") for v in results.values())
    template = (HERE / "rig_report.html").read_text()
    (out / "index.html").write_text(
        template.replace("@score", f"{n} of {len(results)} passed")
        .replace("@buttons", buttons)
        .replace("@cards", "".join(cards))
    )
    (out / "results.json").write_text(json.dumps(results, indent=2))


def manual_run(model, key):
    compile_test(model, key, manual=True)
    env = dict(os.environ, PATH=str(STATE / "jre/bin") + ":" + os.environ["PATH"])
    if (
        sp.run(["pgrep", "-x", "simulator"], check=False, stdout=sp.DEVNULL).returncode
        != 0
    ):
        sim = sp.Popen([STATE / "sdk/bin/simulator"], env=env)
        time.sleep(4)
        if sim.poll() is not None:
            raise RuntimeError("Cannot start Connect IQ simulator")
    program = STATE / "simulator-captures" / model / "TILERUN.PRG"
    return sp.call([STATE / "sdk/bin/monkeydo", program, model], env=env)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--manual",
        choices=MODELS,
        help="Try the buttons or touch controls in a visible Connect IQ simulator",
    )
    parser.add_argument("models", nargs="*")
    parser.add_argument("--out", type=Path, default=HERE / "target" / "run-rig")
    args = parser.parse_args()
    if args.manual and args.models:
        parser.error("Specify one model after --manual")
    if not args.manual and not args.models:
        check_catalog()
    models = list(dict.fromkeys(args.models)) or list(MODELS)
    if not set(models) <= MODELS.keys():
        parser.error("Choose from " + ", ".join(MODELS))
    args.out.mkdir(parents=True, exist_ok=True)
    lock = (STATE / "run-rig.lock").open("w")
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    os.environ.setdefault(
        "JAVA_TOOL_OPTIONS", "-XX:+UseSerialGC -XX:TieredStopAtLevel=1"
    )
    key = builder["signing_key"](STATE)
    if args.manual:
        return manual_run(args.manual, key)
    results = {}
    with ThreadPoolExecutor(3) as pool, contextlib.ExitStack() as active:
        env = active.enter_context(simulator(args.out))
        jobs = {m: pool.submit(compile_test, m, key) for m in models}
        for m in models:
            try:
                timeout_log = args.out / m / "launch-timeout.log"
                timeout_log.unlink(missing_ok=True)
                jobs[m].result()
                try:
                    checks = run(m, args.out, env)
                except LaunchTimeout:
                    # Restart only for a stalled launch. Never retry failed checks.
                    print(m, "startup timeout, restarting simulator", flush=True)
                    (args.out / m / "run.log").replace(timeout_log)
                    active.close()
                    env = active.enter_context(simulator(args.out))
                    checks = run(m, args.out, env)
                check_frames(args.out / m)
                results[m] = f"PASS {checks}"
            except (
                OSError,
                ValueError,
                AssertionError,
                RuntimeError,
                sp.SubprocessError,
            ) as exc:
                results[m] = f"FAIL {exc}"
            print(m, results[m], flush=True)
            report(args.out, results)
    return int(any(r.startswith("FAIL") for r in results.values()))


if __name__ == "__main__":
    raise SystemExit(main())
