#!/usr/bin/env python3
"""A stand-in for the Messages API, for what a real server says only on a bad
day. `serve(plan)` answers each streamed request with the next step of `plan`:
a string is the reply's text, a list the tools the model calls, each a
(name, input) pair, a dict {"status", "type", "message"} an error, a dict
{"refused"} the start of a reply that the model's safeguards then stop, and a
function makes any of these of the request."""

import http.server
import itertools
import json
import threading

CALLS = itertools.count(1)


def blocks(step):
    """The step's content blocks: how each starts, and what fills it."""
    if isinstance(step, str):
        yield {"type": "text", "text": ""}, {"type": "text_delta", "text": step}
        return
    for name, given in step:
        started = {"type": "tool_use", "id": f"toolu_{next(CALLS):02}", "name": name, "input": {}}
        yield started, {"type": "input_json_delta", "partial_json": json.dumps(given)}


def events(step):
    refused = isinstance(step, dict)
    step = step["refused"] if refused else step
    yield {"type": "message_start", "message": {
        "id": f"msg_stand_in_{next(CALLS):02}", "type": "message", "role": "assistant", "model": "claude-stand-in",
        "content": [], "stop_reason": None, "stop_sequence": None,
        "usage": {"input_tokens": 12, "output_tokens": 1}}}
    for index, (started, delta) in enumerate(blocks(step)):
        yield {"type": "content_block_start", "index": index, "content_block": started}
        yield {"type": "content_block_delta", "index": index, "delta": delta}
        yield {"type": "content_block_stop", "index": index}
    why = "end_turn" if isinstance(step, str) else "tool_use"
    delta = {"stop_reason": why, "stop_sequence": None}
    if refused:
        delta = {"stop_reason": "refusal", "stop_sequence": None,
                 "stop_details": {"type": "refusal", "category": "cyber", "explanation": "Stood in for."}}
    yield {"type": "message_delta", "delta": delta,
           "usage": {"output_tokens": 3}}
    yield {"type": "message_stop"}


def serve(plan):
    steps = list(plan)

    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_GET(self):
            self.answer(404, {"type": "error", "error": {"type": "not_found_error", "message": "none"}})

        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers.get("content-length", 0))) or b"{}")
            if not self.path.startswith("/v1/messages") or "count_tokens" in self.path:
                self.answer(404, {"type": "error", "error": {"type": "not_found_error", "message": "none"}})
                return
            step = steps.pop(0) if steps and body.get("stream") else "ok"
            step = step(body) if callable(step) else step
            if isinstance(step, dict) and "status" in step:
                self.answer(step["status"], {"type": "error", "error": {
                    "type": step["type"], "message": step["message"]}})
                return
            self.send_response(200)
            self.send_header("content-type", "text/event-stream")
            self.end_headers()
            for event in events(step):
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
    return f"http://127.0.0.1:{server.server_port}"
