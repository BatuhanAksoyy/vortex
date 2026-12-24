#!/usr/bin/env python3
"""A stand-in for the model behind OpenCode, for what a real one does only on a
bad day or when it likes to: a server that speaks the OpenAI chat API.
`serve(plan)` answers each request with the next step of `plan`: a string is
the reply's text, a list of `call(...)` the tools the model calls, a dict
{"status", "message"} an error and a dict {"text", "finish"} a reply that ends
for that reason. A `plan` that is a dict holds a plan for each conversation,
by words of its first message. A session's title is asked for apart and
answered the same always."""

import http.server
import json
import threading


def call(name, **arguments):
    return {"name": name, "arguments": json.dumps(arguments)}


def serve(plan):
    called = [0]

    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_POST(self):
            size = int(self.headers.get("content-length", 0))
            messages = json.loads(self.rfile.read(size))["messages"]
            if "You name conversations" in json.dumps(messages):
                return self.reply("A stand-in's title", [], "stop")
            steps = plan
            if isinstance(plan, dict):
                first = json.dumps(next(it for it in messages if it["role"] == "user"))
                steps = next(steps for words, steps in plan.items() if words in first)
            step = steps.pop(0) if steps else "ok"
            if isinstance(step, dict) and "status" in step:
                return self.refuse(step)
            if isinstance(step, dict):
                return self.reply(step["text"], [], step["finish"])
            if isinstance(step, str):
                return self.reply(step, [], "stop")
            self.reply("", step, "tool_calls")

        def reply(self, text, calls, finish):
            self.send_response(200)
            self.send_header("content-type", "text/event-stream")
            self.end_headers()
            base = {"id": "stand-in", "object": "chat.completion.chunk", "created": 0, "model": "stand-in"}
            def chunk(delta, finish=None, **more):
                data = {**base, "choices": [{"index": 0, "delta": delta, "finish_reason": finish}], **more}
                self.wfile.write(f"data: {json.dumps(data)}\n\n".encode())
            chunk({"role": "assistant", "content": text})
            for index, one in enumerate(calls):
                called[0] += 1
                chunk({"tool_calls": [{"index": index, "id": f"call_{called[0]}", "type": "function", "function": one}]})
            chunk({}, finish, usage={"prompt_tokens": 1200, "completion_tokens": 30, "total_tokens": 1230})
            self.wfile.write(b"data: [DONE]\n\n")

        def refuse(self, step):
            error = {"message": step["message"], "code": step.get("code")}
            data = json.dumps({"error": error}).encode()
            self.send_response(step["status"])
            self.send_header("content-type", "application/json")
            for name, value in step.get("headers", {}).items():
                self.send_header(name, value)
            self.send_header("content-length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{server.server_port}/v1"
