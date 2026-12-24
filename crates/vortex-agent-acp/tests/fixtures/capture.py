#!/usr/bin/env python3
"""Drive `opencode acp` (or `agy acp`, with AGENT=antigravity) over the Agent Client Protocol (JSON-RPC 2.0 on
stdio) and record both directions as JSONL, one
`{"dir": "in"|"out"|"note", "msg": ...}` per line.

usage: [AGENT=antigravity] capture.py <case> <out.jsonl>
  case: controls | effort | turn | allow | always | deny | cancel | steer | resume | history | mcp | mcp_permission | command

Antigravity offers no "always" choice and no steering, so those two are
skipped for it. "command" runs a tiny turn, then the slash command
`/compact`, as the chat sends one.

"controls" sends no prompt: it starts a session, then sets the model and
the mode with session/set_config_option.
"effort" switches to a model with reasoning variants and picks one.
"turn" runs one tiny turn.
"allow" has the model run `echo vortex` with the shell tool while every
command asks first, and allows it once; "always" remembers it for the project, and "deny" rejects it.
"cancel" starts a turn that would run long and cancels it.
"steer" has the model run two short shell commands and, once the first has
started, sends a second prompt with `_session/steering`, the extension the
agent offers (`_meta.steering`) for joining the running turn.
"resume" runs a tiny turn in a first process, then resumes the session in a
second one with session/resume and runs another; a "note" holds the first
session's id.
"history" runs a tiny turn in a first process, then lists the sessions and
loads that one in a second, which replays its messages.
"mcp" gives the session an MCP server on stdio named vortex, as Vortex gives
its own; the model calls its one tool. "mcp_permission" asks before the call.

What OpenCode does only on a bad day or when its model likes to is captured by
capture_stand_in.py.

Run it in an empty directory outside the repository, then turn the result
into a fixture with scrub.py.
"""
import json, os, sys
from acp import Agent, STRIP

ANTIGRAVITY = os.environ.get("AGENT") == "antigravity"
PROGRAM = os.path.expanduser("~/.local/bin/agy") if ANTIGRAVITY else "opencode"
# The cheapest model each agent offers, and one with other effort options.
MODEL = "gemini-4-hydrogen" if ANTIGRAVITY else "opencode/big-pickle"
REASONING_MODEL = "claude-sonnet-5-5" if ANTIGRAVITY else "opencode/deepseek-v4.1-flash-free"
EFFORT = "thought_level" if ANTIGRAVITY else "effort"

case, out_path = sys.argv[1], sys.argv[2]
env = {k: v for k, v in os.environ.items() if k not in STRIP}
if not ANTIGRAVITY and case in ("allow", "always", "deny", "steer"):
    env["OPENCODE_CONFIG_CONTENT"] = json.dumps({"permission": {"bash": "ask", "edit": "ask"}})
if case == "mcp_permission" and not ANTIGRAVITY:
    env["OPENCODE_CONFIG_CONTENT"] = json.dumps({
        "permissions": [{"action": "vortex_page_title", "resource": "*", "effect": "ask"}]})
log = open(out_path, "w")


def text(words):
    return [{"type": "text", "text": words}]


def choose(kind):
    def answer(request):
        options = request["params"]["options"]
        option = next(o for o in options if o["kind"] == kind)
        return {"outcome": {"outcome": "selected", "optionId": option["optionId"]}}
    return answer


def set_model(agent, session):
    agent.request("session/set_config_option",
                  {"sessionId": session, "configId": "model", "value": MODEL})


# An MCP server on stdio with one tool, `page_title`, that answers a line.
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


def first_session():
    first = Agent(PROGRAM, env)
    first.start()
    session = first.new_session()
    set_model(first, session)
    first.prompt(session, "Remember the word marigold. Reply with the single word ok.")
    first.close()
    log.write(json.dumps({"dir": "note", "msg": {"first_session": session}}) + "\n")
    return session


def run():
    first = first_session() if case in ("resume", "history") else None
    agent = Agent(PROGRAM, env, log)
    agent.start()
    if case == "resume":
        agent.request("session/resume", {"sessionId": first, "cwd": os.getcwd(), "mcpServers": []})
        agent.prompt(first, "Which word did I ask you to remember? Reply with it alone.")
        return agent.close()
    if case == "history":
        agent.request("session/list", {"cwd": os.getcwd()})
        agent.request("session/load", {"sessionId": first, "cwd": os.getcwd(), "mcpServers": []})
        return agent.close()
    mcp = []
    if case in ("mcp", "mcp_permission"):
        with open("tool_server.py", "w") as script:
            script.write(TOOL_SERVER)
        mcp = [{"name": "vortex", "command": sys.executable,
                "args": [os.path.abspath("tool_server.py")], "env": []}]
    session = agent.new_session(mcp)
    set_model(agent, session)
    if case == "controls":
        agent.request("session/set_config_option",
                      {"sessionId": session, "configId": "mode", "value": "plan"})
    elif case == "effort":
        result = agent.request("session/set_config_option",
                               {"sessionId": session, "configId": "model", "value": REASONING_MODEL})
        effort = next(option for option in result["configOptions"] if option["id"] == EFFORT)
        value = next(option["value"] for option in effort["options"]
                     if option["value"] in ("low", "medium", "high"))
        agent.request("session/set_config_option",
                      {"sessionId": session, "configId": EFFORT, "value": value})
    elif case == "turn":
        agent.prompt(session, "Reply with the single word hello.")
    elif case == "command":
        agent.prompt(session, "Reply with the single word hello.")
        agent.prompt(session, "/compact")
    elif case in ("allow", "always", "deny"):
        kind = {"allow": "allow_once", "always": "allow_always", "deny": "reject_once"}[case]
        agent.prompt(session, "Run the shell command `echo vortex`, then reply with the single word done.",
                     choose(kind))
    elif case == "cancel":
        def cancel_once_working(msg):
            if msg.get("method") == "session/update" and not getattr(run, "cancelled", False):
                run.cancelled = True
                agent.write({"jsonrpc": "2.0", "method": "session/cancel",
                             "params": {"sessionId": session}})
        agent.prompt(session, "Count from 1 to 400, one number per line.", during=cancel_once_working)
    elif case == "steer":
        steered = []

        def steer_once_running(msg):
            update = msg.get("params", {}).get("update", {})
            if update.get("sessionUpdate") == "tool_call" and not steered:
                steered.append(agent.send("_session/steering", {
                    "sessionId": session,
                    "prompt": text("Also reply with the word extra on a line of its own when you are done.")}))
        agent.prompt(session, "Run the shell command `sleep 3` with the shell tool, then run it once more, "
                     "then reply with the single word done.", choose("allow_once"), steer_once_running)
    elif case in ("mcp", "mcp_permission"):
        agent.prompt(session, "Call the page_title tool of the vortex MCP server, then reply with "
                     "the title it gave.", choose("allow_once"))
    else:
        raise SystemExit(f"unknown case {case}")
    agent.close()


run()
