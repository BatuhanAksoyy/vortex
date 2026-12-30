#!/usr/bin/env python3
"""Drive `codex app-server` over JSON-RPC on stdio and record both
directions as JSONL, one `{"dir": "in"|"out", "msg": ...}` per line.

usage: capture.py <case> <out.jsonl>
  case: controls | turn | command | deny | edit | interrupt | resume | history
        | picture | view | fast | thinking | subagent | mcp | mcp_approval | mcp_auto_review
        | question | steer | aside | login | slash | config
        | trouble | changes | plan | todo | grant | search | signed_out | stored
        | drawing | refused

"controls" sends no prompt, so it spends no usage: it lists the models and
reads the account and its rate limits, then starts a thread.
"signed_out" sends no prompt either: it lists the models and reads the account
in a Codex folder of its own (`./codex-home`), with no sign-in.
"turn" runs one tiny turn with reasoning summaries on.
"command" has the model run `echo vortex` while every command needs approval,
and accepts it; "deny" declines it instead.
"edit" has the model change one line of note.txt with its patch tool while
edits need approval, and accepts the change.
"interrupt" starts a turn that would run long and interrupts it.
"resume" runs a tiny turn in a first process, then resumes the thread in a
second one and runs another; the second process is recorded, and a "note"
record holds the first thread's id.
"history" runs a tiny turn, then lists the stored threads and reads that one
with its turns, as a reopened chat does.
"picture" sends a red square as a local image beside the text.
"fast" sends no prompt: it lists the models and starts a thread on the fast tier.
"view" has the model open a red square from disk with its image viewer.
"thinking" asks a puzzle at high effort with summaries, so the turn has
several reasoning items around a command.
"subagent" has the model spawn one subagent that replies with a word, wait
for it, and report the word; the subagent's own thread streams on the same
connection, so the capture runs until the main thread's turn completes.
"mcp" gives the thread an MCP server named vortex, as Vortex gives its own,
with its tools approved, while every command needs approval; the model
calls its one tool, whose result holds text and a picture.
"mcp_approval" gives the same server with its tool asking before it runs,
as Vortex gives its terminal tools, and accepts when Codex asks.
"mcp_auto_review" gives the same asking tool with Codex's auto review
reviewing approvals, as Vortex's Auto mode does; whatever still reaches the
client is accepted.
"question" has the model ask the user a question with options, which Codex
allows outside its plan mode only behind the feature the case turns on. The
fixture's words came from a stand-in for the model, a local server set as
`model_provider`; the app-server and its messages are Codex's own.
"steer" has the model run two short shell commands one after the other and,
once the first has started, sends a second message with `turn/steer`, as
Vortex does with a message the user sends while a turn runs.
"aside" does the same with a second message asking for a task to be handed
to a subagent while the model carries on, as Vortex words such a message;
the capture runs until the main thread's turn completes.
"login" sends no prompt: it starts a ChatGPT sign-in in a CODEX_HOME of its
own (`./codex-home`, so the usual login is not touched), prints the sign-in
URL and waits until the sign-in in the browser completes.
"config" sends no prompt, so it spends no usage: in a CODEX_HOME of its own
(`./codex-home`) whose config.toml sets a model and a table, it reads the
config as Vortex's settings page does, sets a key, a key in a table and
takes the model out, then reads it again. Codex refuses a CODEX_HOME under
/tmp, so run it in a directory under the home folder.

The last nine talk to `stand_in.py`, a stand-in for the model, in a CODEX_HOME
of their own, so they spend no usage and need no account; what the app-server
says is Codex's own. Run them in a directory under the home folder too.
"trouble" starts with an MCP server that cannot start and sends two messages:
the server is overloaded and then hangs up before it answers the first, and
refuses the sign-in of the second until Codex gives up.
"changes" has the model change, add and delete a file in one patch, which is
accepted, then ask for another, which is declined with a word on what to do
instead, and then run a command that prints a line every half second.
"plan" runs a turn in Codex's own plan mode, whose answer holds a plan.
"todo" has the model write down its steps and tick them off as it works.
"grant" has the model ask for leave to write in a folder outside its own,
behind the feature the case turns on.
"search" has the model search the web.
"stored" runs a turn in each of two threads, searches what was said in them,
deletes one and lists what is left.
"drawing" has the model draw a picture, and another that cannot be made. Codex
offers its drawing tool only to a ChatGPT account, so the folder holds a
made-up sign-in, which only the stand-in is shown.
"refused" has a config that opens the network to a turn's sandbox, which it
reads. While a review runs, a message with a picture is sent with `turn/steer`,
which a review does not take, so it goes in a turn of its own once the review
ends; the next turn is stopped as soon as it is asked for, which Codex does not
take before it says that the turn started. It ends with the stored thread read.

Run it in an empty directory outside the repository, from a plain terminal,
then turn the result into a fixture with scrub.py.
"""
import base64, datetime, json, os, struct, subprocess, sys, time, zlib

STRIP = {"CLAUDECODE", "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_ENTRYPOINT"}
MODEL = "gpt-6-luna"

case, out_path = sys.argv[1], sys.argv[2]
env = {k: v for k, v in os.environ.items() if k not in STRIP}
STAND_IN = ("trouble", "changes", "plan", "todo", "grant", "search", "stored", "drawing", "refused")
if case in ("login", "config", "signed_out") + STAND_IN:
    env["CODEX_HOME"] = os.path.abspath("codex-home")
    os.makedirs(env["CODEX_HOME"], exist_ok=True)
if case == "config":
    with open(os.path.join(env["CODEX_HOME"], "config.toml"), "w") as config:
        config.write('model = "gpt-6-luna"\n\n[tui]\nnotifications = false\n')
if case in STAND_IN:
    import stand_in
    PATCH = """*** Begin Patch
*** Update File: {0}store.js
@@
-let a = 1;
+let a = 2;
*** Add File: {0}queue.js
+export const queue = [];
+queue.push(1);
*** Delete File: {0}notes.md
*** End Patch"""
    for prefix in ("", "old-"):
        for name, contents in (("store.js", "let a = 1;\nlet b = 1;\n"), ("notes.md", "hello\n")):
            with open(prefix + name, "w") as file:
                file.write(contents)
    refused = {"status": 401, "message": "invalid key"}

    def ticked(first, second, call_id):
        plan = [{"step": "Add queue.js", "status": first},
                {"step": "Flush it when online", "status": second}]
        return dict(stand_in.call("update_plan", plan=plan), call_id=call_id)
    def draw(prompt, call_id):
        code = f"image(await tools.image_gen__imagegen({json.dumps({'prompt': prompt})}));"
        return {"type": "custom_tool_call", "id": f"ctc_{call_id}", "call_id": call_id,
                "namespace": "functions", "name": "exec", "input": code}
    plans = {
        "trouble": [{"status": 503, "message": "overloaded"}, None, "ok"] + [refused] * 9,
        "changes": [[stand_in.patch(PATCH.format(""))], "done",
                    [stand_in.patch(PATCH.format("old-"), "call_second")], "I will leave them.",
                    [stand_in.call("exec_command", cmd="for i in 1 2 3; do echo line $i; sleep 0.5; done")],
                    "ran"],
        "plan": ["Let me see.\n<proposed_plan>\n# Offline queue\n\n1. Add queue.js\n2. Flush it when "
                 "online\n</proposed_plan>", "on it"],
        "todo": [[ticked("in_progress", "pending", "first")],
                 [ticked("completed", "in_progress", "second")],
                 [ticked("completed", "completed", "third")], "Both are done."],
        "grant": [[stand_in.call("request_permissions", reason="The shared folder holds the assets.",
                                 permissions={"file_system": {"write": ["/srv/shared"]}})], "granted"],
        "search": [[{"type": "web_search_call", "id": "ws_1", "status": "completed",
                     "action": {"type": "search", "query": "gpui tab index",
                                "queries": ["gpui tab index"]}},
                    stand_in.message("Found it.")]],
        "drawing": [[draw("A red square on a white wall", "first")], [draw("The same at night", "second")],
                    "The first is done."],
        "refused": [[stand_in.call("exec_command", cmd="sleep 2")], "Nothing to add.", "It is red.", "late"],
        "stored": ["A lantern hangs over the door.", "Nothing yet."],
    }
    extra = {"trouble": '[mcp_servers.linear]\ncommand = "/nonexistent/linear"\n',
             "refused": "[sandbox_workspace_write]\nnetwork_access = true\nwritable_roots = [\"/srv/shared\"]\n",
             "todo": "[tools.update_plan]\nenabled = true\n",
             "grant": "[features]\nrequest_permissions_tool = true\n"}.get(case, "")
    env = {k: v for k, v in env.items()
           if not k.startswith(("CLAUDE", "OPENAI")) and "proxy" not in k.lower()}
    square = ("iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEUlEQVR4nGP4z8DA8B+MgBgAHfAD/dPQfSYAAAAASUVORK5CYII=")
    url = stand_in.serve(plans[case], drawings=[square, {"status": 400, "message": "It cannot be drawn."}])
    if case == "drawing":
        def part(claims):
            return base64.urlsafe_b64encode(json.dumps(claims).encode()).decode().rstrip("=")
        account = {"chatgpt_plan_type": "plus", "chatgpt_account_id": "stand-in", "chatgpt_user_id": "stand-in"}
        token = ".".join([part({"alg": "none", "typ": "JWT"}),
                          part({"exp": int(time.time()) + 86400, "email": "stand-in@example.com",
                                "https://api.openai.com/auth": account}), part({})])
        now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        with open(os.path.join(env["CODEX_HOME"], "auth.json"), "w") as sign_in:
            json.dump({"auth_mode": "chatgpt", "last_refresh": now, "tokens": {
                "id_token": token, "access_token": token, "refresh_token": "none",
                "account_id": "stand-in"}}, sign_in)
        extra = f'chatgpt_base_url = "{url}/backend-api"\n[features]\nenable_request_compression = false\n'
    with open(os.path.join(env["CODEX_HOME"], "config.toml"), "w") as config:
        config.write(f"""model = "{MODEL}"
model_provider = "stand_in"
{extra}
[model_providers.stand_in]
name = "{'OpenAI' if case == 'drawing' else 'Stand-in'}"
requires_openai_auth = {str(case == 'drawing').lower()}
base_url = "{url}"
wire_api = "responses"
stream_max_retries = 2
request_max_retries = 0
""")
log = open(out_path, "w")


class Server:
    def __init__(self, recorded=True):
        self.proc = subprocess.Popen(["codex", "app-server"], stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                     env=env, text=True, bufsize=1)
        self.recorded = recorded
        self.next_id = 0

    def write(self, obj):
        if self.recorded:
            log.write(json.dumps({"dir": "in", "msg": obj}) + "\n")
        self.proc.stdin.write(json.dumps(obj) + "\n")
        self.proc.stdin.flush()

    def read(self):
        line = self.proc.stdout.readline()
        if not line:
            raise SystemExit("app-server closed its output")
        msg = json.loads(line)
        if self.recorded:
            log.write(json.dumps({"dir": "out", "msg": msg}) + "\n")
        return msg

    def request(self, method, params, answer=None):
        """Sends a request and returns its result, answering server requests
        that come first with `answer(request)`."""
        self.next_id += 1
        ident = self.next_id
        self.write({"id": ident, "method": method, "params": params})
        while True:
            msg = self.read()
            if msg.get("id") == ident and "method" not in msg:
                return msg.get("result", msg.get("error"))
            self.serve(msg, answer)

    def serve(self, msg, answer):
        if "id" in msg and "method" in msg:
            result = answer(msg) if answer else {"decision": "decline"}
            self.write({"id": msg["id"], "result": result})

    def until(self, method, answer=None):
        while True:
            msg = self.read()
            self.serve(msg, answer)
            if msg.get("method") == method:
                return msg

    def start(self):
        params = {"clientInfo": {"name": "vortex", "title": "Vortex", "version": "0.0.0"}}
        if case in STAND_IN:
            params["capabilities"] = {"experimentalApi": True}
        self.request("initialize", params)
        self.write({"method": "initialized"})

    def close(self):
        self.proc.stdin.close()
        self.proc.wait(timeout=30)


STEER = "Also reply with the word extra on a line of its own when you are done."
# As Vortex wraps a message the user asks to run beside the turn.
ASIDE = ("The user sent this while you work. Before your next step, spawn one subagent with the task below, "
         "and do not wait for it; then carry on with your own task as before. The task:\n\n"
         "Read the file note.txt and report its first word.")


def text(words):
    return [{"type": "text", "text": words, "text_elements": []}]


def thread(server, **params):
    started = server.request("thread/start", {"cwd": os.getcwd(), "model": MODEL, **params})
    return started["thread"]["id"]


def turn(server, thread_id, items, answer=None, **params):
    server.request("turn/start", {"threadId": thread_id, "input": items, **params}, answer)
    return server.until("turn/completed", answer)


def accept(_request):
    return {"decision": "accept"}


def accept_tool(request):
    if request.get("method") == "mcpServer/elicitation/request":
        return {"action": "accept", "content": None}
    return {"decision": "accept"}


def answer_question(request):
    if request.get("method") == "item/tool/requestUserInput":
        questions = request["params"]["questions"]
        return {"answers": {asked["id"]: {"answers": [asked["options"][-1]["label"]]}
                            for asked in questions}}
    return {"decision": "decline"}


def square_png(path, size=16):
    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))
    raw = b"".join(b"\x00" + b"\xff\x00\x00" * size for _ in range(size))
    png = (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0))
           + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))
    with open(path, "wb") as file:
        file.write(png)


# An MCP server on stdio with one tool, `page_title`, that answers with a
# line of text and a red square.
TOOL_SERVER = r'''
import base64, json, sys
PNG = sys.argv[1]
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
        picture = base64.b64encode(open(PNG, "rb").read()).decode()
        send({"jsonrpc": "2.0", "id": ident, "result": {"content": [
            {"type": "text", "text": "The page is titled Vortex."},
            {"type": "image", "data": picture, "mimeType": "image/png"}]}})
    elif ident is not None:
        send({"jsonrpc": "2.0", "id": ident, "result": {}})
'''


def run():
    if case == "resume":
        first = Server(recorded=False)
        first.start()
        first_id = thread(first)
        turn(first, first_id, text("Remember the word marigold. Reply with the single word ok."))
        first.close()
        log.write(json.dumps({"dir": "note", "msg": {"first_thread": first_id}}) + "\n")
    server = Server()
    server.start()
    if case == "controls":
        server.request("model/list", {})
        server.request("account/read", {"refreshToken": False})
        server.request("account/rateLimits/read", None)
        thread(server)
    elif case == "signed_out":
        server.request("model/list", {})
        server.request("account/read", {"refreshToken": False})
    elif case == "login":
        started = server.request("account/login/start", {"type": "chatgpt"})
        print("Sign in at:", started.get("authUrl"), flush=True)
        # The account reads as none until the server says account/updated.
        server.until("account/login/completed")
        server.until("account/updated")
        server.request("account/read", {"refreshToken": False})
    elif case == "config":
        read = {"cwd": os.getcwd(), "includeLayers": False}
        server.request("config/read", read)
        for key, value in (("model_reasoning_effort", "high"), ("tui.notifications", True),
                           ("model", None)):
            server.request("config/value/write",
                           {"keyPath": key, "value": value, "mergeStrategy": "replace"})
        server.request("config/read", read)
    elif case == "slash":
        subprocess.run(["git", "init", "-q"], check=True)
        with open("note.txt", "w") as note:
            note.write("Example text.\n")
        subprocess.run(["git", "add", "note.txt"], check=True)
        thread_id = thread(server, approvalPolicy="never", sandbox="read-only")
        done = turn(server, thread_id, text("Reply with the single word ok."))
        if done["params"]["turn"]["status"] != "completed":
            raise SystemExit("seed turn failed")
        server.request("thread/compact/start", {"threadId": thread_id})
        server.until("turn/completed")
        server.request("review/start", {
            "threadId": thread_id, "target": {"type": "uncommittedChanges"}, "delivery": "inline",
        })
        server.until("turn/completed")
    elif case == "turn":
        turn(server, thread(server), text("Reply with the single word ok."), summary="concise", effort="low")
    elif case in ("command", "deny"):
        answer = accept if case == "command" else None
        thread_id = thread(server, approvalPolicy="untrusted", sandbox="read-only")
        turn(server, thread_id, text("Run the shell command `echo vortex` and reply with its output."), answer)
    elif case == "edit":
        with open("note.txt", "w") as note:
            note.write("one\ntwo\nthree\n")
        thread_id = thread(server, approvalPolicy="untrusted", sandbox="workspace-write")
        turn(server, thread_id, text(
            "Without running any command, use apply_patch to change the line `two` in note.txt to "
            "`TWO`. Change nothing else."), accept)
    elif case == "question":
        thread_id = thread(server, config={"features": {"default_mode_request_user_input": True}})
        turn(server, thread_id, text(
            "Ask me with your request_user_input tool whether notes should be kept in SQLite or in "
            "JSON files, then reply with the single word stored."), answer_question)
    elif case == "interrupt":
        thread_id = thread(server)
        started = server.request("turn/start", {"threadId": thread_id, "input": text(
            "Count from 1 to 400, one number per line.")})
        server.until("item/agentMessage/delta")
        server.request("turn/interrupt", {"threadId": thread_id, "turnId": started["turn"]["id"]})
        server.until("turn/completed")
    elif case == "resume":
        server.request("thread/resume", {"threadId": first_id})
        turn(server, first_id, text("Which word did I ask you to remember? Reply with it alone."))
    elif case == "history":
        thread_id = thread(server)
        turn(server, thread_id, text("Reply with the single word ok."))
        server.request("thread/list", {"cwd": os.getcwd()})
        server.request("thread/read", {"threadId": thread_id, "includeTurns": True})
    elif case == "thinking":
        thread_id = thread(server, approvalPolicy="never", sandbox="read-only")
        turn(server, thread_id, text(
            "Think it through carefully: how many weekdays fall between 3 March 2031 and 17 April "
            "2031 inclusive? Then run `date +%Y` and reply with the count and the year."),
            accept, summary="auto", effort="high")
    elif case in ("steer", "aside"):
        if case == "aside":
            with open("note.txt", "w") as note:
                note.write("lantern is the first word\n")
        thread_id = thread(server, approvalPolicy="never", sandbox="workspace-write")
        started = server.request("turn/start", {"threadId": thread_id, "input": text(
            "Run the shell command `sleep 4`, then run it once more, then reply with the single "
            "word done.")})
        while server.until("item/started")["params"]["item"]["type"] != "commandExecution":
            pass
        server.request("turn/steer", {"threadId": thread_id,
                                      "expectedTurnId": started["turn"]["id"],
                                      "input": text(STEER if case == "steer" else ASIDE)})
        while True:
            done = server.until("turn/completed")
            if done["params"]["threadId"] == thread_id:
                break
    elif case == "trouble":
        thread_id = thread(server)
        for _ in range(2):
            turn(server, thread_id, text("Reply with the single word ok."))
    elif case == "changes":
        thread_id = thread(server, approvalPolicy="untrusted", sandbox="workspace-write")
        turn(server, thread_id, text("Raise a, add a queue and drop the notes."), accept)

        def steer_away(request):
            server.request("turn/steer", {
                "threadId": thread_id, "expectedTurnId": request["params"]["turnId"],
                "input": text("Leave the old files alone.")})
            return {"decision": "decline"}
        turn(server, thread_id, text("Now the old ones."), steer_away)
        turn(server, thread_id, text("Count to three."), accept)
    elif case == "plan":
        thread_id = thread(server, approvalPolicy="on-request", sandbox="read-only")
        for mode, words in (("plan", "Add an offline queue."), ("default", "Implement the plan.")):
            settings = {"model": MODEL, "reasoning_effort": None, "developer_instructions": None}
            turn(server, thread_id, text(words),
                 collaborationMode={"mode": mode, "settings": settings})
    elif case == "todo":
        turn(server, thread(server), text("Add a queue and flush it when online."))
    elif case == "grant":
        thread_id = thread(server, approvalPolicy="on-request", sandbox="workspace-write")
        turn(server, thread_id, text("Put the logo in the shared folder."),
             lambda request: {"permissions": request["params"]["permissions"], "scope": "turn"})
    elif case == "search":
        turn(server, thread(server), text("Look up how tab indexes work in gpui."))
    elif case == "drawing":
        turn(server, thread(server), text("Draw a red square, by day and at night."))
    elif case == "refused":
        subprocess.run(["git", "init", "-q"], check=True)
        server.request("config/read", {"cwd": os.getcwd(), "includeLayers": False})
        thread_id = thread(server, approvalPolicy="on-request", sandbox="workspace-write")
        server.request("review/start", {
            "threadId": thread_id, "target": {"type": "uncommittedChanges"}, "delivery": "inline"})
        started = server.until("turn/started")["params"]["turn"]["id"]
        while server.until("item/started")["params"]["item"]["type"] != "commandExecution":
            pass
        square = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEUlEQVR4nGP4z8DA8B+MgBgAHfAD/dPQfSYAAAAASUVORK5CYII=")
        picture = [{"type": "image", "url": "data:image/png;base64," + base64.b64encode(square).decode()}]
        message = text("Which colour is this?") + picture
        server.request("turn/steer", {"threadId": thread_id, "expectedTurnId": started, "input": message})
        server.until("turn/completed")
        server.request("turn/start", {"threadId": thread_id, "input": message})
        server.until("turn/completed")
        asked = server.request("turn/start", {"threadId": thread_id, "input": text("Now paint the door.")})
        server.request("turn/interrupt", {"threadId": thread_id, "turnId": asked["turn"]["id"]})
        started = server.until("turn/started")["params"]["turn"]["id"]
        server.request("turn/interrupt", {"threadId": thread_id, "turnId": started})
        server.until("turn/completed")
        server.request("thread/read", {"threadId": thread_id, "includeTurns": True})
    elif case == "stored":
        first = thread(server)
        turn(server, first, text("What hangs over the door?"))
        turn(server, thread(server), text("Is there news?"))
        server.request("thread/search", {"searchTerm": "LANTERN", "limit": 100})
        server.request("thread/delete", {"threadId": first})
        server.request("thread/list", {"cwd": os.getcwd()})
    elif case == "subagent":
        thread_id = thread(server)
        server.request("turn/start", {"threadId": thread_id, "input": text(
            "Spawn exactly one subagent with the prompt `Reply with the single word heron.` "
            "Wait for it, then reply with the word it gave.")})
        while True:
            done = server.until("turn/completed")
            if done["params"]["threadId"] == thread_id:
                break
    elif case == "picture":
        square_png("square.png")
        items = text("What color is this square? Reply with the color alone.")
        items.append({"type": "localImage", "path": os.path.abspath("square.png")})
        turn(server, thread(server), items)
    elif case == "fast":
        # No prompt, so no usage; needs an account whose models list a fast tier.
        server.request("model/list", {})
        thread(server, serviceTier="priority")
    elif case == "view":
        square_png("square.png")
        thread_id = thread(server, approvalPolicy="never", sandbox="read-only")
        turn(server, thread_id, text(
            "Look at the file square.png with your view_image tool, then reply with its color alone."))
    elif case in ("mcp", "mcp_approval", "mcp_auto_review"):
        square_png("square.png")
        with open("tool_server.py", "w") as file:
            file.write(TOOL_SERVER)
        vortex = {
            "command": sys.executable,
            "args": [os.path.abspath("tool_server.py"), os.path.abspath("square.png")],
            "default_tools_approval_mode": "approve",
        }
        policy, answer = "untrusted", None
        extra = {}
        if case in ("mcp_approval", "mcp_auto_review"):
            vortex["tools"] = {"page_title": {"approval_mode": "prompt"}}
            policy, answer = "on-request", accept_tool
        if case == "mcp_auto_review":
            extra["approvalsReviewer"] = "auto_review"
        config = {"mcp_servers": {"vortex": vortex}}
        thread_id = thread(server, approvalPolicy=policy, sandbox="workspace-write", config=config,
                           **extra)
        turn(server, thread_id, text(
            "Call the page_title tool of the vortex MCP server once, then reply with the title it "
            "gave and the color of the picture it returned."), answer)
    else:
        raise SystemExit(f"unknown case {case}")
    server.close()


run()
