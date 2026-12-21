"""Two releases served by the real FastAPI routes with a tiny Trunk stand-in."""

import base64
import hashlib
import json
import shutil
import sys
import tempfile
from pathlib import Path

from starlette.testclient import TestClient


def integrity(data):
    return "sha384-" + base64.b64encode(hashlib.sha384(data).digest()).decode()


# A minimal valid WASM module. The stub checks boot order and the bridge calls
# made during a backup, never serialises real worlds or exercises Rust.
WASM = bytes.fromhex("0061736d01000000")
GLUE = b"""
export default async function init({ module_or_path }) {
    await WebAssembly.instantiateStreaming(fetch(module_or_path));
    window.__axenstax_start = () => window.starts = (window.starts || 0) + 1;
}
export async function backup_before_upgrade() {
    const rows = await axenstax_list_worlds('local');
    for (const row of rows) await axenstax_load_world('local', row.name, true);
    if (window.refuseBackup) throw new Error('Test refusal');
    await axenstax_profile_download('fixture.axeprofile', new Uint8Array([1]));
    return 'Fixture backup complete';
}
"""


def responses():
    with TestClient(app) as client:
        sw = client.get("/sw.js").raise_for_status().text
        assets = json.loads(sw.split("const ASSETS = ")[1].split(";")[0])
        for path in [*assets, "/sw.js", "/static/world_store.js"]:
            response = client.get(path).raise_for_status()
            headers = {k: v for k, v in response.headers.items()
                       if k in {"content-type", "content-security-policy", "cache-control", "vary"}}
            yield path, [headers, base64.b64encode(response.content).decode()]


with tempfile.TemporaryDirectory() as directory:
    root = Path(directory)
    site = root / "tools/sites/game"
    dist = root / "game/engine/dist"
    source = Path(__file__).resolve().parents[2]
    shutil.copytree(source / "tools/sites/game/static", site / "static")
    shutil.copyfile(source / "tools/sites/game/app.py", site / "app.py")
    dist.mkdir(parents=True)
    sys.path.insert(0, str(site))
    engine = "/axenstax-engine-abc123"
    html = (source / "game/engine/index.html").read_text()
    html = html.replace("</head>", f"""
        <link rel="modulepreload" href="{engine}.js" crossorigin="anonymous" integrity="{integrity(GLUE)}">
        <link rel="preload" href="{engine}_bg.wasm" crossorigin="anonymous" integrity="{integrity(WASM)}" as="fetch" type="application/wasm">
        </head>""")
    html = html.replace("</body>", f"""
        <script type="module">
        import init, * as bindings from '{engine}.js';
        await init({{ module_or_path: '{engine}_bg.wasm' }});
        window.wasmBindings = bindings;
        dispatchEvent(new CustomEvent('TrunkApplicationStarted'));
        </script></body>""")
    (dist / "index.html").write_text(html)
    (dist / "loading_tips.json").write_text("[]")
    (dist / f"{engine[1:]}.js").write_bytes(GLUE)
    (dist / f"{engine[1:]}_bg.wasm").write_bytes(WASM)
    from app import app

    game = dict(responses())
    # A script-only rollout with identical engine artefacts.
    with (site / "static/bech32.js").open("a") as script:
        script.write("\nwindow.nextRelease = true;\n")
    print(json.dumps([game, dict(responses())]))
