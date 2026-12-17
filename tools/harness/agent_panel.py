"""Agent panel regression using a fake local Codex, never the user's agent or library.

Build with --release --features devtools (on CLT-only Macs also gpui_platform/runtime_shaders).
Run python3 tools/harness/agent_panel.py (needs Pillow). Artifacts stay in a temporary directory.
"""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib
from PIL import Image, ImageChops

here = Path(__file__).resolve().parent
repo = here.parent.parent
work = Path(tempfile.mkdtemp(prefix="quiet-agent-panel-")).resolve()
library = work / "library"
shutil.copytree(here / "lib_clean", library)
(library / "preferences.json").write_text(json.dumps({
    "language": "en", "english": True, "appearance": "light", "opaque_window": True,
    "auto_update": False, "quick_hotkey": False, "seen_version": tomllib.loads((repo / "Cargo.toml").read_text())["package"]["version"],
}))
project = work / "project with spaces and a deliberately long directory name for layout verification"
project.mkdir()
other = work / "other-project"
other.mkdir()
bin_dir = work / "bin"
bin_dir.mkdir()
(bin_dir / "quiet_fixture.py").write_text(r'''
import json, os, subprocess
from pathlib import Path

def lookup(context, record):
    cli = context["cli"]
    assert Path(cli).is_file(), context
    env = dict(os.environ, QUIET_NO_TELEMETRY="1")
    guide = subprocess.run([cli, *context["guide_args"]], capture_output=True, text=True, check=True, timeout=10, env=env).stdout
    assert "quiet find" in guide and "--library" in guide
    roots = []
    for library in context["libraries"]:
        root = Path(library["path"]).resolve()
        assert root.is_relative_to(Path(os.environ["AGENT_FIXTURE_LOG"]).parent.resolve()), root
        assert root != Path.cwd().resolve(), root
        result = subprocess.run([cli, "find", "QUIET_PANEL_LIBRARY_TOKEN", "--library", str(root), "--json"],
            capture_output=True, text=True, check=True, timeout=10, env=env)
        assert json.loads(result.stdout)["total"] == 1, result.stdout
        roots.append(str(root))
    assert roots
    record({"quiet_lookup":{"cli":cli,"roots":roots,"cwd":str(Path.cwd()),"guide_loaded":True}})
    return "LIBRARY_LOOKUP_OK"
''')
fake = bin_dir / "codex"
fake.write_text(f"#!{sys.executable}\n" + r'''
import json, os, sys, time
from pathlib import Path
from quiet_fixture import lookup
log = Path(os.environ["AGENT_FIXTURE_LOG"])
def record(v):
    with log.open("a") as f: f.write(json.dumps(v) + "\n")
def emit(v):
    print(json.dumps(v), flush=True)
def finish(text, delta=None):
    emit({"method":"item/agentMessage/delta","params":{"itemId":str(turn),"delta":text if delta is None else delta}})
    emit({"method":"item/completed","params":{"item":{"type":"agentMessage","id":str(turn),"text":text}}})
    emit({"method":"turn/completed","params":{"turn":{"id":str(turn),"status":"completed"}}})
record({"started":os.getcwd(),"pid":os.getpid()})
turn = 0
quiet_library = None
for line in sys.stdin:
    v = json.loads(line)
    record(v)
    method, p = v.get("method"), v.get("params", {})
    if method == "initialize": emit({"id":v["id"],"result":{}})
    elif method == "thread/start":
        assert Path(p["cwd"]).resolve() == Path.cwd()
        assert p["approvalPolicy"] == "on-request"
        emit({"id":v["id"],"result":{"thread":{"id":"fixture"},"model":"fixture-default"}})
    elif method == "model/list":
        if os.environ.get("AGENT_FIXTURE_MODE") == "error":
            emit({"id":v["id"],"error":{"code":-32000,"message":"Fixture catalog unavailable"}})
        elif p.get("cursor") == "second":
            emit({"id":v["id"],"result":{"data":[{"model":"fixture-b","displayName":"Fixture B"}]}})
        else:
            emit({"id":v["id"],"result":{"data":[{"id":"catalog-a","model":"fixture-a","displayName":"Fixture A"}],"nextCursor":"second"}})
    elif method == "turn/start":
        turn += 1
        emit({"id":v["id"],"result":{"turn":{"id":str(turn)}}})
        emit({"method":"turn/started","params":{"turn":{"id":str(turn)}}})
        prompt = p["input"][0]["text"]
        try:
            context = json.loads(prompt)
            if isinstance(context, dict) and "referenced_documents" in context:
                quiet_library = context.get("quiet_library", quiet_library)
                prompt = context["user_message"]
        except json.JSONDecodeError:
            pass
        if prompt == "library-search":
            finish(lookup(quiet_library, record))
        elif prompt == "**markdown-demo**":
            finish("## Rendered heading\n\n**Bold** *italic* ~~strike~~ `inline` [Docs](https://example.com)\n\n- first\n  - nested\n\n> Quoted reply\n\n---")
        elif prompt == "markdown-code":
            partial = "```rust\nlet message = \"A deliberately long code line for horizontal scrolling in a narrow chat panel\";\n"
            emit({"method":"item/agentMessage/delta","params":{"itemId":str(turn),"delta":partial}})
            time.sleep(1.5)
            suffix = "```\n\n| Name | Value | State | Description |\n| --- | --- | --- | --- |\n| 中文 | **ready** | open | details |"
            finish(partial + suffix, delta=suffix)
        elif prompt == "approval":
            emit({"id":"approve","method":"item/commandExecution/requestApproval","params":{
                "command":"echo fixture", "reason":"Fixture approval", "cwd":os.getcwd()}})
        elif prompt == "reference-error":
            emit({"method":"turn/completed","params":{"turn":{"id":str(turn),"status":"failed","error":{"message":"Fixture turn failed"}}}})
        elif prompt != "slow": finish("Fixture response " + str(turn))
    elif v.get("id") == "approve":
        assert v["result"]["decision"] in ("accept", "decline")
        finish(v["result"]["decision"] + " fixture")
    elif method == "turn/interrupt":
        emit({"id":v["id"],"result":{}})
        emit({"method":"turn/completed","params":{"turn":{"id":str(turn),"status":"interrupted"}}})
''')
fake.chmod(0o755)
fake_claude = bin_dir / "claude"
fake_claude.write_text(f"#!{sys.executable}\n" + r'''
import json, os, sys
from pathlib import Path
from quiet_fixture import lookup
log = Path(os.environ["CLAUDE_FIXTURE_LOG"])
def record(v):
    with log.open("a") as f: f.write(json.dumps(v) + "\n")
def emit(v):
    print(json.dumps(v), flush=True)
busy = False
def finish(turn, text):
    global busy
    busy = False
    msg_id = "msg_" + str(turn)
    emit({"type":"stream_event","parent_tool_use_id":None,"event":{"type":"message_start","message":{"id":msg_id}}})
    emit({"type":"stream_event","parent_tool_use_id":None,"event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"hidden thinking"}}})
    emit({"type":"stream_event","parent_tool_use_id":None,"event":{"type":"content_block_delta","delta":{"type":"text_delta","text":text}}})
    emit({"type":"assistant","parent_tool_use_id":None,"message":{"id":msg_id,"content":[{"type":"thinking","thinking":"hidden thinking"},{"type":"text","text":text}]}})
    emit({"type":"result","subtype":"success","is_error":False,"result":text})
record({"started":os.getcwd(),"pid":os.getpid()})
turn = 0
quiet_library = None
for line in sys.stdin:
    v = json.loads(line)
    record(v)
    t = v.get("type")
    if t == "control_request":
        req_id = v["request_id"]
        req = v["request"]
        sub = req.get("subtype")
        if sub == "initialize":
            emit({"type":"control_response","response":{"subtype":"success","request_id":req_id,"response":{"models":[
                {"value":"default","displayName":"Default (recommended)"},
                {"value":"claude-fixture-a","displayName":"Claude Fixture A"},
                {"value":"claude-fixture-b","displayName":"Claude Fixture B"},
            ]}}})
        elif sub == "set_model":
            emit({"type":"control_response","response":{"subtype":"success","request_id":req_id,"response":{"model":req.get("model")}}})
        elif sub == "interrupt":
            emit({"type":"control_response","response":{"subtype":"success","request_id":req_id,"response":{}}})
            if busy:
                busy = False
                emit({"type":"result","subtype":"error_during_execution","is_error":True,"errors":["interrupted"]})
    elif t == "user":
        turn += 1
        busy = True
        prompt = v["message"]["content"]
        try:
            context = json.loads(prompt)
            if isinstance(context, dict) and "referenced_documents" in context:
                quiet_library = context.get("quiet_library", quiet_library)
                prompt = context["user_message"]
        except json.JSONDecodeError:
            pass
        if prompt == "library-search":
            finish(turn, lookup(quiet_library, record))
        elif prompt == "claude-approval":
            emit({"type":"control_request","request_id":"claude_perm","request":{
                "subtype":"can_use_tool","tool_name":"Write","display_name":"Write","description":"note.md",
                "input":{"file_path":str(Path.cwd() / "note.md"),"content":"hello"}}})
        elif prompt != "claude-slow":
            finish(turn, "Claude fixture response " + str(turn))
    elif t == "control_response":
        resp = v["response"]
        if resp.get("request_id") == "claude_perm":
            body = resp["response"]
            if body["behavior"] == "allow":
                assert body["updatedInput"]["file_path"].endswith("note.md"), body
            else:
                assert body["behavior"] == "deny", body
            finish(turn, body["behavior"] + " claude")
''')
fake_claude.chmod(0o755)

def run(name, steps, fixture_mode="normal", lib=library):
    folder = work / name
    folder.mkdir()
    script = folder / "script.txt"
    script.write_text(f"resize 1200 800\nwait 600\nmove 600 400\n{steps}\nquit\n")
    binary = Path(os.environ.get("FDL_BIN", repo / "target/release/quiet_md"))
    assert b"devtools: cannot read" in binary.read_bytes(), "Build with --features devtools"
    env = dict(os.environ, QUIET_MD_HOME=str(lib), FDL_SCRIPT=str(script), FDL_SHOTS=str(folder),
               FDL_NOBLINK="1", PATH=str(bin_dir) + os.pathsep + os.defpath,
               AGENT_FIXTURE_LOG=str(work / "protocol.jsonl"),
               CLAUDE_FIXTURE_LOG=str(work / "claude-protocol.jsonl"), AGENT_FIXTURE_MODE=fixture_mode)
    with (folder / "log").open("w") as log:
        result = subprocess.run([str(binary)], env=env, cwd=folder, stdout=log, stderr=log, timeout=40)
    assert result.returncode == 0, (folder / "log").read_text()
    assert (folder / "final.png").exists(), f"No screenshot; see {folder}"

run("conversation", f"""
shot collapsed
click 1158 757
wait 100
click 900 649
type hello
key enter
wait 100
shot no-directory
pick {project}
click 813 683
wait 150
click 900 649
type hello
key enter
wait 1000
shot first-response
click 1038 683
wait 1500
shot models
click 1000 641
wait 100
click 900 649
type selected-model
key enter
wait 300
click 1038 683
wait 1500
click 1000 577
wait 100
click 900 649
type restored-model
key enter
wait 300
move 813 683
wait 700
shot directory-tooltip
click 1152 172
wait 100
shot folded
click 1158 757
wait 100
shot resumed
click 900 649
type approval
key enter
wait 400
shot approval
anchor agent-approve
wait 400
shot approved
click 900 649
type approval
key enter
wait 300
anchor agent-deny
wait 300
shot declined
click 900 649
type slow
key enter
wait 300
click 1038 683
wait 1500
shot model-disabled
click 1137 683
wait 300
shot stopped
click 1116 172
wait 100
click 900 649
type new-session
key enter
wait 400
pick {other}
click 813 683
wait 100
click 900 649
type changed-directory
key enter
wait 400
shot final
""")
records = [json.loads(line) for line in (work / "protocol.jsonl").read_text().splitlines()]
starts = [r["started"] for r in records if "started" in r]
assert starts == [str(project), str(project), str(other)], starts
turns = [r for r in records if r.get("method") == "turn/start"]
assert len(turns) == 8, records
assert [r["params"]["model"] for r in turns[:3]] == ["fixture-default", "fixture-b", "fixture-default"], turns[:3]
assert len([r for r in records if r.get("method") == "thread/start"]) == 3
assert len([r for r in records if r.get("method") == "model/list"]) == 4
assert any(r.get("id") == "approve" and r.get("result", {}).get("decision") == "accept" for r in records)
assert any(r.get("id") == "approve" and r.get("result", {}).get("decision") == "decline" for r in records)
assert any(r.get("method") == "turn/interrupt" for r in records)
settings = json.loads((library / ".quiet/settings.json").read_text())
assert settings["agent_directory"] == str(other)
(work / "empty-clipboard.txt").write_text("")
run("markdown", f"""
click 1158 757
wait 100
click 900 649
type **markdown-demo**
key enter
wait 500
move 600 400
shot inline
click 1116 172
wait 100
click 900 649
type markdown-code
key enter
wait 500
shot streaming-code
wait 1700
shot code-table
wheel 1000 400 0 200
wait 100
shot wide-table
wheel 1000 315 0 200
wait 100
shot scrolled-code
clip text {work / 'empty-clipboard.txt'}
click 1126 273
wait 100
click 900 649
key cmd-v
key enter
wait 300
shot copied-code
shot final
""")
def changed_region(before, after, box):
    a = Image.open(work / "markdown" / f"{before}.png").convert("RGB")
    b = Image.open(work / "markdown" / f"{after}.png").convert("RGB")
    scale = a.width / 1200
    crop = tuple(round(v * scale) for v in box)
    return ImageChops.difference(a.crop(crop), b.crop(crop)).getbbox() is not None
assert changed_region("code-table", "wide-table", (800, 360, 1170, 445)), "Wide table did not scroll"
assert changed_region("wide-table", "scrolled-code", (814, 305, 1164, 330)), "Code block did not scroll"
for name in ["collapsed", "folded"]:
    image = Image.open(work / "conversation" / f"{name}.png").convert("RGB")
    x, y = round(1199 * image.width / 1200), round(200 * image.height / 800)
    assert min(image.getpixel((x, y))) >= 250, f"Collapsed floating card still covers the note: {name}"
run("small-window", """
resize 500 340
wait 150
click 458 298
wait 150
shot small
click 452 92
wait 150
shot final
""")
small_img = Image.open(work / "small-window" / "small.png").convert("RGB")
small_closed = Image.open(work / "small-window" / "final.png").convert("RGB")
assert small_img.getpixel((round(452 * small_img.width / 500), round(92 * small_img.height / 340))) != small_closed.getpixel((round(452 * small_closed.width / 500), round(92 * small_closed.height / 340))), "Small-window close button was clipped or did not collapse card"
library_dark = work / "library-dark"
shutil.copytree(here / "lib_clean", library_dark)
(library_dark / "preferences.json").write_text(json.dumps({
    "language": "en", "english": True, "appearance": "dark", "opaque_window": True,
    "auto_update": False, "quick_hotkey": False, "seen_version": tomllib.loads((repo / "Cargo.toml").read_text())["package"]["version"],
}))
run("dark-mode", f"""
click 1158 757
wait 150
pick {other}
click 813 683
wait 150
click 900 649
type dark-hello
key enter
wait 500
shot final
""", lib=library_dark)
dark_img = Image.open(work / "dark-mode" / "final.png").convert("RGB")
assert max(dark_img.getpixel((round(900 * dark_img.width / 1200), round(400 * dark_img.height / 800)))) < 80, "Dark mode card background is not dark"
run("focus-mode", """
check-agent-references setup
wait 100
click 1158 757
wait 150
key cmd-.
wait 250
shot hidden
key cmd-.
wait 250
shot final
check-agent-references home
""")
focus_hidden = Image.open(work / "focus-mode" / "hidden.png").convert("RGB")
focus_restored = Image.open(work / "focus-mode" / "final.png").convert("RGB")
assert min(focus_hidden.getpixel((round(1143 * focus_hidden.width / 1200), round(757 * focus_hidden.height / 800)))) >= 250, "Agent avatar remained visible in focus mode"
assert focus_hidden.getpixel((round(1143 * focus_hidden.width / 1200), round(757 * focus_hidden.height / 800))) != focus_restored.getpixel((round(1143 * focus_restored.width / 1200), round(757 * focus_restored.height / 800))), "Agent avatar did not restore after exiting focus mode"
run("reopen", "click 1158 757\nwait 100\nclick 900 649\ntype reopened\nkey enter\nwait 400\nshot final")
run("home-header", "key cmd-alt-home\nwait 200\nclick 1158 757\nwait 100\nclick 1152 172\nwait 100\nshot final")
run("model-error", "click 1158 757\nwait 100\nclick 1038 683\nwait 1500\nshot model-error\nkey escape\nwait 100\nclick 900 649\ntype after-model-error\nkey enter\nwait 400\nshot final", fixture_mode="error")
run("document-references", """
check-agent-references setup
wait 100
click 1158 757
wait 100
check-agent-references check-a
shot reference-added
click 1152 172
wait 100
click 1158 757
wait 100
check-agent-references check-a
check-agent-references edit-a
check-agent-references preview-a
click 1152 172
wait 100
click 1158 757
wait 100
click 900 649
type live-reference
key enter
wait 300
check-agent-references exit-preview
check-agent-references open-b
wait 150
click 900 649
type pinned-reference
key enter
wait 300
click 1152 172
wait 100
click 1158 757
wait 100
check-agent-references check-both
shot reference-two
click 900 649
type two-references
key enter
wait 300
check-agent-references reopen-a
wait 150
click 900 649
type reopened-reference
key enter
wait 300
check-agent-references peer
wait 150
click 900 649
type peer-reference
key enter
wait 300
click 900 649
type reference-error
key enter
wait 300
click 900 649
type retry-reference
key enter
wait 300
check-agent-references close-peer
wait 100
check-agent-references disconnect
click 900 649
type reconnected-reference
key enter
wait 300
click 1152 560
wait 100
click 1152 560
wait 100
check-agent-references check-empty
click 900 649
type without-reference
key enter
wait 300
click 1152 172
wait 100
check-agent-references home
wait 100
click 1158 757
wait 100
check-agent-references check-empty
shot reference-home
click 1152 172
wait 100
check-agent-references settings
wait 100
click 1158 757
wait 100
check-agent-references check-empty
check-agent-references missing
wait 100
click 900 649
type missing-reference
key enter
wait 100
check-agent-references check-missing
shot final
""")
records = [json.loads(line) for line in (work / "protocol.jsonl").read_text().splitlines()]
assert [r["started"] for r in records if "started" in r][-1] == str(other)
assert any(r.get("method") == "turn/start" and "after-model-error" in r["params"]["input"][0]["text"] for r in records)
contexts = {}
bootstraps = {}
plain = []
for record in records:
    if record.get("method") != "turn/start":
        continue
    text = record["params"]["input"][0]["text"]
    try:
        context = json.loads(text)
    except json.JSONDecodeError:
        plain.append(text)
        continue
    contexts[context["user_message"]] = context["referenced_documents"]
    bootstraps[context["user_message"]] = "quiet_library" in context
assert len(contexts["live-reference"]) == 1
assert contexts["live-reference"][0]["title"] == "Reference A"
assert "UPDATEDA" in contexts["live-reference"][0]["markdown"]
assert contexts["pinned-reference"][0]["id"] == contexts["live-reference"][0]["id"]
assert "markdown" not in contexts["pinned-reference"][0]
assert not bootstraps["pinned-reference"]
assert [doc["title"] for doc in contexts["two-references"]] == ["Reference A", "Reference B"]
assert "markdown" not in contexts["two-references"][0]
assert "UNSAVEDB" in contexts["two-references"][1]["markdown"]
assert "REOPENEDA" in contexts["reopened-reference"][0]["markdown"]
assert "PEERA" in contexts["peer-reference"][0]["markdown"]
assert all("markdown" not in doc for doc in contexts["reference-error"])
assert all("markdown" in doc for doc in contexts["retry-reference"])
assert all("markdown" in doc for doc in contexts["reconnected-reference"])
assert bootstraps["retry-reference"] and bootstraps["reconnected-reference"]
assert contexts["without-reference"] == []
assert any("A deliberately long code line" in text for text in [*plain, *contexts]), "Code copy/paste lost the original code"
assert "missing-reference" not in plain and "missing-reference" not in contexts
for path in library.rglob("*.xml"):
    assert not any(marker in path.read_text() for marker in ["selected-model", "restored-model", "after-model-error"]), f"Agent input edited a note: {path}"
for record in records:
    if "pid" not in record:
        continue
    try:
        os.kill(record["pid"], 0)
    except ProcessLookupError:
        continue
    raise AssertionError(f"Agent process survived application exit: {record['pid']}")

claude_switch_lib = work / "library-claude"
shutil.copytree(library, claude_switch_lib)
run("claude-and-switch", """
click 1158 757
wait 150
click 900 649
type codex-before-switch
key enter
wait 1000
click 845 172
wait 150
shot backend-menu
row Claude Code
wait 150
click 900 649
type claude-hello
key enter
wait 1000
shot claude-reply
click 1152 560
wait 100
click 1038 683
wait 300
shot claude-models
click 1000 641
wait 100
click 900 649
type claude-model-b
key enter
wait 500
click 1038 683
wait 300
click 1000 577
wait 100
click 900 649
type claude-model-default
key enter
wait 500
click 900 649
type claude-approval
key enter
wait 500
shot claude-approval
anchor agent-approve
wait 400
click 900 649
type claude-approval
key enter
wait 400
anchor agent-deny
wait 400
click 900 649
type claude-slow
key enter
wait 300
click 1137 683
wait 300
shot claude-stopped
click 845 172
wait 150
row Codex
wait 150
shot back-to-codex
click 900 649
type codex-after-switch
key enter
wait 500
click 845 172
wait 150
row Claude Code
wait 150
shot final
""", lib=claude_switch_lib)

def unwrap_prompt(text):
    try:
        context = json.loads(text)
        if isinstance(context, dict) and "referenced_documents" in context:
            return context["user_message"], context["referenced_documents"]
    except json.JSONDecodeError:
        pass
    return text, []

claude_records = [json.loads(line) for line in (work / "claude-protocol.jsonl").read_text().splitlines()]
assert [r["started"] for r in claude_records if "started" in r] == [str(other)], claude_records
set_models = [r["request"]["model"] for r in claude_records if r.get("type") == "control_request" and r["request"].get("subtype") == "set_model"]
assert set_models == ["claude-fixture-b", "default"], set_models
claude_user_msgs = [unwrap_prompt(r["message"]["content"]) for r in claude_records if r.get("type") == "user"]
assert [m for m, _ in claude_user_msgs] == ["claude-hello", "claude-model-b", "claude-model-default", "claude-approval", "claude-approval", "claude-slow"], claude_user_msgs
assert [d["title"] for d in claude_user_msgs[0][1]] == ["Reference A"], claude_user_msgs[0]
assert any(r.get("type") == "control_response" and r["response"].get("request_id") == "claude_perm" and r["response"]["response"]["behavior"] == "allow" for r in claude_records)
assert any(r.get("type") == "control_response" and r["response"].get("request_id") == "claude_perm" and r["response"]["response"]["behavior"] == "deny" for r in claude_records)
assert any(r.get("type") == "control_request" and r["request"].get("subtype") == "interrupt" for r in claude_records)
writeback_lib = work / "library-writeback"
shutil.copytree(library, writeback_lib)
run("writeback", """
check-agent-writeback setup
key enter
wait 500
check-agent-writeback select
wait 100
shot selection-menu
row Ask AI
wait 100
check-agent-writeback selection
check-agent-writeback polish
key enter
wait 500
shot selection-reply
check-agent-writeback move
click 1000 352
wait 100
check-agent-writeback replace
key cmd-z
wait 100
check-agent-writeback undo
key cmd-shift-z
wait 100
check-agent-writeback redo
check-agent-writeback summarize
check-agent-writeback continue
check-agent-writeback guards
check-agent-writeback insert
check-agent-writeback ask-again
wait 100
check-agent-writeback selection
shot final
""", lib=writeback_lib)
limits_lib = work / "library-reference-limits"
shutil.copytree(library, limits_lib)
run("reference-limits", """
check-agent-references setup
check-agent-references oversize
key enter
wait 100
check-agent-references check-oversize-unsaved
check-agent-references save-oversize
key enter
wait 800
check-agent-references check-oversize
shot document-limit
check-agent-references total-limit
key enter
wait 800
check-agent-references check-total-limit
shot final
""", lib=limits_lib)
library_tools_lib = work / "library-for-tools"
shutil.copytree(library, library_tools_lib)
run("library-tools", """
check-agent-library setup
key enter
wait 800
click 900 649
type library-search
key enter
wait 800
check-agent-library add-library
click 900 649
type library-search
key enter
wait 800
click 845 172
wait 100
row Claude Code
wait 100
click 900 649
type library-search
key enter
wait 800
check-agent-library check
shot final
""", lib=library_tools_lib)
codex_all = [json.loads(line) for line in (work / "protocol.jsonl").read_text().splitlines()]
claude_records = [json.loads(line) for line in (work / "claude-protocol.jsonl").read_text().splitlines()]
lookups = [r["quiet_lookup"] for r in [*codex_all, *claude_records] if "quiet_lookup" in r]
assert [len(r["roots"]) for r in lookups] == [1, 1, 2, 2], lookups
assert all(r["guide_loaded"] and r["cwd"] == str(work / "library-tools") for r in lookups), lookups
tool_turns = [r["params"]["input"][0]["text"] for r in codex_all if r.get("method") == "turn/start" and unwrap_prompt(r["params"]["input"][0]["text"])[0] == "library-search"]
assert len(tool_turns) == 3 and "quiet_library" in json.loads(tool_turns[0]), tool_turns
assert tool_turns[1] == "library-search", tool_turns
assert len(json.loads(tool_turns[2])["quiet_library"]["libraries"]) == 2
writeback_requests = [unwrap_prompt(r["params"]["input"][0]["text"]) for r in codex_all if r.get("method") == "turn/start"]
whole = next(d for text, d in writeback_requests if text == "writeback-whole")
assert "PRIVATE_FULL_DOCUMENT" in whole[0]["markdown"].replace("\\_", "_"), whole
selection_requests = [d for text, d in writeback_requests if text.startswith("Polish the provided text")]
assert len(selection_requests) == 1 and len(selection_requests[0]) == 1, selection_requests
assert selection_requests[0][0]["markdown"] == "待润色文本", selection_requests
codex_switch_threads = [r for r in codex_all if r.get("method") == "turn/start" and unwrap_prompt(r["params"]["input"][0]["text"])[0] in ("codex-before-switch", "codex-after-switch")]
assert len(codex_switch_threads) == 2 and codex_switch_threads[0]["params"]["threadId"] == codex_switch_threads[1]["params"]["threadId"], codex_switch_threads
assert "markdown" in unwrap_prompt(codex_switch_threads[0]["params"]["input"][0]["text"])[1][0]
assert unwrap_prompt(codex_switch_threads[1]["params"]["input"][0]["text"])[1] == []
oversize_docs = next(d for text, d in writeback_requests if text == "oversize")
assert len(oversize_docs) == 1 and oversize_docs[0].get("read_via_cli") is True and "markdown" not in oversize_docs[0], oversize_docs
assert isinstance(oversize_docs[0].get("path"), str) and oversize_docs[0]["path"] and isinstance(oversize_docs[0].get("library"), str) and oversize_docs[0]["library"], oversize_docs
assert oversize_docs[0]["chars"] > 20000, oversize_docs
total_limit_docs = next(d for text, d in writeback_requests if text == "total-limit")
assert len(total_limit_docs) == 3, total_limit_docs
assert all("markdown" in d and "read_via_cli" not in d for d in total_limit_docs[:2]), total_limit_docs
assert total_limit_docs[2].get("read_via_cli") is True and "markdown" not in total_limit_docs[2], total_limit_docs
assert isinstance(total_limit_docs[2].get("path"), str) and total_limit_docs[2]["path"] and isinstance(total_limit_docs[2].get("library"), str) and total_limit_docs[2]["library"], total_limit_docs
claude_settings = json.loads((claude_switch_lib / ".quiet/settings.json").read_text())
assert claude_settings["agent_backend"] == "claude", claude_settings
for record in [*codex_all, *claude_records]:
    if "pid" not in record:
        continue
    try:
        os.kill(record["pid"], 0)
    except ProcessLookupError:
        continue
    raise AssertionError(f"Agent process survived application exit: {record['pid']}")
print(f"Agent panel: conversation, fold, approval, stop, new session, directory change, Claude Code, backend switching, document writeback, reference limits and library tools passed. Artifacts: {work}")
