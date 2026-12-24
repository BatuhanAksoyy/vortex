#!/usr/bin/env python3
"""A stand-in for the Messages API, for what a real server says only on a bad
day. `serve(plan)` answers each streamed request with the next step of `plan`:
a string is the reply's text, a dict {"status", "type", "message"} an error."""

import http.server
import json
import threading


def events(text):
    yield {"type": "message_start", "message": {
        "id": "msg_stand_in", "type": "message", "role": "assistant", "model": "claude-stand-in",
        "content": [], "stop_reason": None, "stop_sequence": None,
        "usage": {"input_tokens": 12, "output_tokens": 1}}}
    yield {"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}
    yield {"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": text}}
    yield {"type": "content_block_stop", "index": 0}
    yield {"type": "message_delta", "delta": {"stop_reason": "end_turn", "stop_sequence": None},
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
            if isinstance(step, dict):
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
