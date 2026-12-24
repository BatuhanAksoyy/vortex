"""An agent spoken to over the Agent Client Protocol (JSON-RPC 2.0 on stdio),
with both directions recorded as JSONL, one
`{"dir": "in"|"out"|"note", "msg": ...}` per line."""

import json, os, subprocess

STRIP = {"CLAUDECODE", "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_ENTRYPOINT"}


class Agent:
    def __init__(self, program, env, log=None):
        self.proc = subprocess.Popen([program, "acp"], stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                     env=env, text=True, bufsize=1)
        self.log = log
        self.next_id = 0

    def record(self, direction, obj):
        if self.log:
            self.log.write(json.dumps({"dir": direction, "msg": obj}) + "\n")
            self.log.flush()

    def write(self, obj):
        self.record("in", obj)
        self.proc.stdin.write(json.dumps(obj) + "\n")
        self.proc.stdin.flush()

    def read(self):
        line = self.proc.stdout.readline()
        if not line:
            raise SystemExit("the agent closed its output")
        msg = json.loads(line)
        self.record("out", msg)
        return msg

    def send(self, method, params):
        self.next_id += 1
        self.write({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params})
        return self.next_id

    def request(self, method, params, answer=None, during=None):
        """Sends a request and returns its result, answering the agent's
        requests with `answer(request)` and showing each notification to
        `during(msg)` meanwhile."""
        ident = self.send(method, params)
        while True:
            msg = self.read()
            if msg.get("id") == ident and "method" not in msg:
                return msg.get("result", msg.get("error"))
            self.serve(msg, answer)
            if during and "method" in msg and "id" not in msg:
                during(msg)

    def serve(self, msg, answer):
        if "id" in msg and "method" in msg:
            result = answer(msg) if answer else {"outcome": {"outcome": "cancelled"}}
            self.write({"jsonrpc": "2.0", "id": msg["id"], "result": result})

    def follow(self, done, answer=None):
        """Reads on, with no request open, until `done(msg)`."""
        while True:
            msg = self.read()
            self.serve(msg, answer)
            if done(msg):
                return

    def start(self):
        self.request("initialize", {
            "protocolVersion": 1,
            "clientCapabilities": {"fs": {"readTextFile": False, "writeTextFile": False},
                                   "terminal": False,
                                   "elicitation": {"form": {}},
                                   "_meta": {"opencode/child-session-updates": True}},
            "clientInfo": {"name": "vortex", "title": "Vortex", "version": "0.0.0"}})

    def new_session(self, mcp=()):
        return self.request("session/new", {"cwd": os.getcwd(), "mcpServers": list(mcp)})["sessionId"]

    def prompt(self, session, words, answer=None, during=None):
        return self.request("session/prompt", {"sessionId": session, "prompt": [{"type": "text", "text": words}]},
                            answer, during)

    def close(self):
        self.proc.stdin.close()
        self.proc.kill()
