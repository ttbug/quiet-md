"""Memos protects open pages while the current window is on GPUI's stack."""
import os
from pathlib import Path
import subprocess
import tempfile

repo = Path(__file__).resolve().parents[2]
work = Path(tempfile.mkdtemp(prefix="quiet-memos-windows-"))
script = work / "script.txt"
script.write_text("wait 300\ncheck-memos-windows\nquit\n")
binary = Path(os.environ.get("FDL_BIN", repo / "target/release/quiet_md"))
env = dict(os.environ, QUIET_MD_HOME=str(work / "library"), QUIET_MD_LOG_DIR=str(work / "logs"), FDL_SCRIPT=str(script), FDL_SHOTS=str(work))
with (work / "log").open("w") as log:
    result = subprocess.run([str(binary)], env=env, cwd=repo, stdout=log, stderr=subprocess.STDOUT, timeout=60)
output = (work / "log").read_text()
assert result.returncode == 0 and "memos-windows: PASS" in output, f"{work}\n{output}"
assert "PANIC" not in output, output
print(f"memos_windows: passed; artifacts: {work}")
