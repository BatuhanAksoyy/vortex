#!/usr/bin/env python3
"""A stand-in for the model behind Codex, for what a real one does only on a
bad day or when it likes to. `serve(plan)` answers each request for a response
with the next step of `plan`: a string is the reply's text, a list the items
the model puts out, a dict {"status", "message"} an error and None a
connection that breaks off. Each request for a drawing is answered with the
next of `drawings`: a picture in base64, or such an error."""

import http.server
import json
import threading


def message(text):
    return {"type": "message", "role": "assistant", "id": "msg_stand_in",
            "content": [{"type": "output_text", "text": text, "annotations": []}]}


def call(name, **arguments):
    return {"type": "function_call", "id": f"fc_{name}", "call_id": f"call_{name}",
            "name": name, "arguments": json.dumps(arguments)}


def patch(text, call_id="call_patch"):
    return {"type": "custom_tool_call", "id": f"ctc_{call_id}", "call_id": call_id,
            "name": "apply_patch", "input": text}


def serve(plan, seen=None, drawings=()):
    steps, drawings = list(plan), list(drawings)

    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_GET(self):
            self.answer(404, {"error": {"message": "none"}})

        def do_POST(self):
            raw = self.rfile.read(int(self.headers.get("content-length", 0)))
            if self.path.endswith("/images/generations"):
                drawn = drawings.pop(0)
                if isinstance(drawn, dict):
                    self.answer(drawn["status"], {"error": {"message": drawn["message"]}})
                else:
                    self.answer(200, {"created": 1, "data": [{"b64_json": drawn}]})
                return
            if not self.path.endswith("/responses"):
                self.answer(404, {"error": {"message": "none"}})
                return
            if seen is not None:
                seen.append(raw)
            step = steps.pop(0) if steps else "ok"
            if isinstance(step, dict):
                self.answer(step["status"], {"error": {"message": step["message"]}})
                return
            self.send_response(200)
            self.send_header("content-type", "text/event-stream")
            self.end_headers()
            self.event({"type": "response.created", "response": {"id": "resp_stand_in"}})
            if step is None:
                self.close_connection = True
                return
            for index, item in enumerate([message(step)] if isinstance(step, str) else step):
                self.event({"type": "response.output_item.added", "output_index": index, "item": item})
                self.event({"type": "response.output_item.done", "output_index": index, "item": item})
            self.event({"type": "response.completed", "response": {
                "id": "resp_stand_in", "usage": {
                    "input_tokens": 1200, "input_tokens_details": {"cached_tokens": 0},
                    "output_tokens": 30, "output_tokens_details": {"reasoning_tokens": 0},
                    "total_tokens": 1230}}})

        def event(self, event):
            self.wfile.write(f"event: {event['type']}\ndata: {json.dumps(event)}\n\n".encode())

        def answer(self, status, body):
            data = json.dumps(body).encode()
            self.send_response(status)
            self.send_header("content-type", "application/json")
            self.send_header("content-length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{server.server_port}/v1"
