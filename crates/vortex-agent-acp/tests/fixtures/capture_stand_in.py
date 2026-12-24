#!/usr/bin/env python3
"""Capture what `opencode acp` tells when things go another way than in
capture.py: the model is `stand_in.py`, a local server that says what the case
needs, so nothing is spent and nobody signs in.

usage: [OPENCODE=path] capture_stand_in.py <case> <out.jsonl>

"tools" has the model use each tool that has a row of its own, with edits
asked about: a read, an edit, a file made and one written over, a picture, a
command that fails, searches and a page that cannot be read.
"patch" is a model that changes files with one patch: four files, asked
about.
"folder" asks before files outside the project are touched, and a skill.
"question" asks two questions; the first is answered in own words.
"dismissed" is one question that is turned down.
"subagent" starts a subagent, which runs a command that is asked about and
starts one of its own; both go on after the turn, and a second one fails.
"trouble" has a server that is busy, then allows no more for an hour, then
refuses the sign-in, then a model that is cut off three times.
"compact" compacts twice; the second summary is no summary.
"reopened" lists the conversations in a second process, the subagent's own
among them, and loads one with a picture, a file, an edit, a question and a
subagent.
"scripts" has the model run two scripts, one that calls a server's tool.

Run it in an empty directory outside the repository and outside /tmp, then
turn the result into a fixture with scrub.py.
"""
import base64, json, os, shutil, sys, tempfile
import stand_in
from acp import Agent, STRIP
from stand_in import call

case, out_path = sys.argv[1], sys.argv[2]
WORK = os.getcwd()
PIXEL = ("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGA"
         "hKmMIQAAAABJRU5ErkJggg==")
PATCH = """*** Begin Patch
*** Update File: a.js
@@
-let a = 1;
+let a = 2;
 let b = 2;
*** Add File: new.js
+one
+two
*** Delete File: old.md
*** Update File: c.js
*** Move to: d.js
@@
-x
+y
*** End Patch
"""
SUMMARY = "\n".join(f"## {title}\n- (none)\n" for title in (
    "Objective", "Requirements", "Decisions", "Work State", "Next Move", "Relevant Files",
    "Important Context"))
DATABASE = {"question": "Which database?", "header": "Database", "options": [
    {"label": "SQLite", "description": "One file"}, {"label": "Postgres", "description": "A server"}]}
PARTS = {"question": "Which parts?", "header": "Parts", "multiple": True, "options": [
    {"label": "API", "description": "The server"}, {"label": "UI", "description": "The app"}]}
BUSY = {"status": 503, "message": "Overloaded"}
SPENT = {"status": 429, "message": "You exceeded your current quota.", "code": "insufficient_quota",
         "headers": {"retry-after": "3600"}}
CUT = {"text": "Half an answer", "finish": "length"}


def delegate(name, words):
    return call("subagent", agent="general", description=name, prompt=words)


PLANS = {
    "tools": [[call("read", path="store.js")],
              [call("edit", path="store.js", oldString="let a = 1;", newString="let a = 2;")],
              [call("write", path="queue.js", content="export const q = [];\n")],
              [call("write", path="store.js", content="let a = 2;\nlet c = 3;\n")],
              [call("read", path="logo.png")],
              [call("shell", command="echo hi; echo there; exit 3", description="Says hi")],
              [call("grep", pattern="let", path=".")], [call("glob", pattern="*.js")],
              [call("webfetch", url="http://127.0.0.1:1/")], "done"],
    "patch": [[call("patch", patchText=PATCH)], "done"],
    "folder": [[call("write", path="../shared/a.txt", content="x\n")],
               [call("read", path="../shared/a.txt")], "done"],
    "question": [[call("question", questions=[DATABASE, PARTS])], "done"],
    "dismissed": [[call("question", questions=[DATABASE])], "done"],
    "subagent": {"count the files": [[call("shell", command="ls")],
                                     [delegate("Read one", "look inside")], "Two files.", "Two files."],
                 "look inside": ["It is empty."],
                 "fail at it": [{"status": 400, "message": "Bad request"}],
                 "please delegate": [[delegate("Count the files", "count the files")], "Started it.",
                                     "They are two.", [delegate("Fail", "fail at it")], "Started it.",
                                     "It failed."]},
    "trouble": [BUSY, "Here again.", SPENT, {"status": 401, "message": "Invalid API key"}, CUT, CUT, CUT],
    "compact": ["hello", SUMMARY, "Not a summary", "Not a summary"],
    "reopened": {"look at these": [
        "Seen.", [call("edit", path="store.js", oldString="let a = 1;", newString="let a = 2;")], "Edited.",
        [call("question", questions=[DATABASE])], "Noted.",
        [delegate("Count the files", "count the files")], "Started it.", "They are two."],
        "count the files": ["Two files."]},
    "scripts": [[call("execute", code="const title = await tools.vortex.page_title({});\nreturn title;")],
                [call("execute", code="return 1 + 1;")], "done"],
}
ASKED = {"tools": ["edit"], "patch": ["edit"], "folder": ["external_directory"], "subagent": ["shell"]}


def environment():
    """OpenCode with a home of its own, and the stand-in as its only model."""
    home = tempfile.mkdtemp(prefix="opencode-home")
    # Models of this name are given the patch tool in place of edit and write.
    model = "gpt-5" if case == "patch" else "one"
    config = {
        "model": f"stand/{model}", "autoupdate": False, "share": "disabled",
        "permissions": [{"action": action, "resource": "*", "effect": "ask"} for action in ASKED.get(case, [])],
        "provider": {"stand": {
            "npm": "@ai-sdk/openai-compatible", "name": "Stand-in",
            "options": {"baseURL": stand_in.serve(PLANS[case]), "apiKey": "none"},
            "models": {model: {"name": "One", "tool_call": True, "attachment": True,
                               "modalities": {"input": ["text", "image"], "output": ["text"]},
                               "limit": {"context": 200000, "output": 8000}}}}}}
    kept = {key: value for key, value in os.environ.items()
            if key not in STRIP and "proxy" not in key.lower()}
    folders = {f"XDG_{name}_HOME": f"{home}/{name.lower()}" for name in ("CONFIG", "DATA", "CACHE", "STATE")}
    return home, {**kept, **folders, "HOME": home, "OPENCODE_CONFIG_CONTENT": json.dumps(config),
                  "OPENCODE_DISABLE_MODELS_FETCH": "1"}


def files():
    for name, text in {"store.js": "let a = 1;\nlet b = 2;\n", "a.js": "let a = 1;\nlet b = 2;\n",
                       "old.md": "gone\n", "c.js": "x\n", "note.txt": "note\n"}.items():
        with open(name, "w") as file:
            file.write(text)
    with open("logo.png", "wb") as file:
        file.write(base64.b64decode(PIXEL))


def answer(request):
    if request["method"] != "elicitation/create":
        return {"outcome": {"outcome": "selected", "optionId": "once"}}
    if case == "dismissed":
        return {"action": "decline"}
    given = {"q0": "SQLite"} if case == "reopened" else {"q0_custom": "DuckDB", "q1": ["API", "UI"]}
    return {"action": "accept", "content": given}


def says(words):
    """Whether a message is the main conversation's text `words`."""
    return lambda msg: (msg.get("method") == "session/update"
                        and msg["params"]["update"].get("content", {}).get("text") == words)


def run(env, log):
    program = os.environ.get("OPENCODE", "opencode")
    agent = Agent(program, env, None if case == "reopened" else log)
    agent.start()
    mcp = []
    if case == "scripts":
        with open("tool_server.py", "w") as script:
            script.write(TOOL_SERVER)
        mcp = [{"name": "vortex", "command": sys.executable, "args": [f"{WORK}/tool_server.py"], "env": []}]
    session = agent.new_session(mcp)
    if case == "subagent":
        agent.prompt(session, "please delegate", answer)
        agent.follow(says("They are two."), answer)
        agent.prompt(session, "and one that fails", answer)
        agent.follow(says("It failed."), answer)
    elif case == "trouble":
        for words in ("hi", "go on", "go on", "go on"):
            agent.prompt(session, words)
    elif case == "compact":
        for words in ("hi", "/compact", "/compact"):
            agent.prompt(session, words)
    elif case == "reopened":
        agent.request("session/prompt", {"sessionId": session, "prompt": [
            {"type": "text", "text": "look at these"},
            {"type": "image", "mimeType": "image/png", "data": PIXEL},
            {"type": "resource_link", "uri": f"file://{WORK}/note.txt", "name": "note.txt"}]})
        for words in ("edit it", "ask me", "delegate it"):
            agent.prompt(session, words, answer)
        agent.follow(says("They are two."))
        agent.close()
        log.write(json.dumps({"dir": "note", "msg": {"first_session": session}}) + "\n")
        agent = Agent(program, env, log)
        agent.start()
        agent.request("session/list", {"cwd": WORK})
        agent.request("session/load", {"sessionId": session, "cwd": WORK, "mcpServers": []})
    else:
        agent.prompt(session, "go", answer)
    agent.close()


# As capture.py's.
TOOL_SERVER = r'''
import json, sys
def send(msg):
    sys.stdout.write(json.dumps(msg) + "\n")
    sys.stdout.flush()
for line in sys.stdin:
    msg = json.loads(line)
    method, ident = msg.get("method"), msg.get("id")
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": ident, "result": {
            "protocolVersion": msg["params"]["protocolVersion"],
            "capabilities": {"tools": {}}, "serverInfo": {"name": "vortex", "version": "0"}}})
    elif method == "tools/list":
        send({"jsonrpc": "2.0", "id": ident, "result": {"tools": [{
            "name": "page_title", "description": "The title of the page open in the browser.",
            "inputSchema": {"type": "object", "properties": {}}}]}})
    elif method == "tools/call":
        send({"jsonrpc": "2.0", "id": ident, "result": {"content": [
            {"type": "text", "text": "The page is titled Vortex."}]}})
    elif ident is not None:
        send({"jsonrpc": "2.0", "id": ident, "result": {}})
'''

files()
home, env = environment()
try:
    with open(out_path, "w") as log:
        run(env, log)
finally:
    shutil.rmtree(home, ignore_errors=True)
