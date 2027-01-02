#!/usr/bin/env python3
"""ADM JSON-RPC 2.0 over stdio Sidecar Plugin (transfer.executor starter).

Protocol framing follows LSP-style Content-Length headers on stdin/stdout.
Diagnostics must only be written to stderr so stdout remains a clean JSON-RPC stream.
"""

from __future__ import annotations

import json
import os
import sys
import threading
import time
import urllib.parse
import urllib.request
from typing import Any, BinaryIO

PLUGIN_ID = "community.example-sidecar"
PLUGIN_VERSION = "0.1.0"
ERR_METHOD_NOT_FOUND = -32601
ERR_INVALID_PARAMS = -32602
ERR_INTERNAL_ERROR = -32603
ERR_REQUEST_CANCELLED = -32800


def log_stderr(message: str) -> None:
    sys.stderr.write(f"[{PLUGIN_ID}] {message}\n")
    sys.stderr.flush()


class JsonRpcTransport:
    """Thread-safe LSP-framed (Content-Length) JSON-RPC 2.0 transport over stdio."""

    def __init__(self, reader: BinaryIO, writer: BinaryIO) -> None:
        self._reader = reader
        self._writer = writer
        self._write_lock = threading.Lock()

    def read_message(self) -> dict[str, Any] | None:
        headers: dict[str, str] = {}
        while True:
            line = self._reader.readline()
            if not line:
                return None
            if line in (b"\r\n", b"\n"):
                break
            decoded = line.decode("ascii", errors="replace").strip()
            if ":" in decoded:
                k, v = decoded.split(":", 1)
                headers[k.strip().lower()] = v.strip()

        length_raw = headers.get("content-length")
        if length_raw is None:
            return None
        length = int(length_raw)
        payload = self._reader.read(length)
        if len(payload) < length:
            return None
        return json.loads(payload.decode("utf-8"))

    def send_message(self, payload: dict[str, Any]) -> None:
        body = json.dumps(payload, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
        frame = f"Content-Length: {len(body)}\r\n\r\n".encode("ascii") + body
        with self._write_lock:
            self._writer.write(frame)
            self._writer.flush()

    def send_result(self, req_id: Any, result: Any) -> None:
        self.send_message({"jsonrpc": "2.0", "id": req_id, "result": result})

    def send_error(self, req_id: Any, code: int, message: str) -> None:
        self.send_message(
            {"jsonrpc": "2.0", "id": req_id, "error": {"code": code, "message": message}}
        )

    def send_notification(self, method: str, params: dict[str, Any]) -> None:
        self.send_message({"jsonrpc": "2.0", "method": method, "params": params})


class SidecarServer:
    """Implements ADM Sidecar lifecycle + transfer.executor JSON-RPC methods."""

    def __init__(self, transport: JsonRpcTransport) -> None:
        self._transport = transport
        self._lock = threading.Lock()
        self._cancel_by_req_id: dict[Any, threading.Event] = {}
        self._cancel_by_task_id: dict[str, threading.Event] = {}
        self._settings: dict[str, Any] = {}
        self._shutting_down = False

    def serve_forever(self) -> None:
        while not self._shutting_down:
            msg = self._transport.read_message()
            if msg is None:
                break
            self._dispatch(msg)

    def _dispatch(self, msg: dict[str, Any]) -> None:
        method = msg.get("method")
        req_id = msg.get("id")
        params = msg.get("params") or {}

        if method == "$/cancelRequest":
            self._handle_cancel(params)
            return

        if method == "initialize":
            self._settings = params.get("settings") or {}
            self._transport.send_result(
                req_id,
                {
                    "protocol_version": "0.2.0",
                    "plugin_id": PLUGIN_ID,
                    "version": PLUGIN_VERSION,
                    "capabilities": ["transfer_executor"],
                    "provides": ["transfer.executor"],
                },
            )
            return

        if method == "shutdown":
            self._shutting_down = True
            self._cancel_all()
            if req_id is not None:
                self._transport.send_result(req_id, None)
            return

        if method == "transfer/can_handle":
            self._handle_can_handle(req_id, params)
            return

        if method == "transfer/execute":
            worker = threading.Thread(
                target=self._handle_execute, args=(req_id, params), daemon=True
            )
            worker.start()
            return

        if req_id is not None:
            self._transport.send_error(req_id, ERR_METHOD_NOT_FOUND, f"Unknown method: {method}")

    def _handle_cancel(self, params: dict[str, Any]) -> None:
        target_id = params.get("id")
        task_id = params.get("task_id")
        with self._lock:
            if target_id is not None and target_id in self._cancel_by_req_id:
                self._cancel_by_req_id[target_id].set()
            if isinstance(task_id, str) and task_id in self._cancel_by_task_id:
                self._cancel_by_task_id[task_id].set()

    def _cancel_all(self) -> None:
        with self._lock:
            for ev in self._cancel_by_req_id.values():
                ev.set()

    def _handle_can_handle(self, req_id: Any, params: dict[str, Any]) -> None:
        url = str(params.get("url") or "")
        host = str(params.get("host") or urllib.parse.urlparse(url).hostname or "").lower()
        matched = host == "example.com" or host.endswith(".example.com")
        self._transport.send_result(
            req_id,
            {
                "can_handle": matched,
                "mode": "sidecar_http" if matched else None,
                "reason": "Matched example.com sidecar executor" if matched else "Host not matched",
            },
        )

    def _emit_progress(
        self,
        task_id: str,
        stage: str,
        downloaded: int,
        total: int | None,
        speed_bps: int,
        message: str | None = None,
    ) -> None:
        percent = (downloaded * 100.0 / total) if (total and total > 0) else None
        self._transport.send_notification(
            "$/progress",
            {
                "task_id": task_id,
                "stage": stage,
                "downloaded_bytes": downloaded,
                "total_bytes": total,
                "speed_bps": speed_bps,
                "percent": percent,
                "message": message,
            },
        )

    def _handle_execute(self, req_id: Any, params: dict[str, Any]) -> None:
        task_id = str(params.get("task_id") or "")
        url = str(params.get("url") or "")
        output_path = str(params.get("output_path") or "")
        headers = params.get("headers") or {}

        if not task_id or not url or not output_path:
            self._transport.send_error(
                req_id, ERR_INVALID_PARAMS, "task_id, url, and output_path are required"
            )
            return

        cancel_event = threading.Event()
        with self._lock:
            self._cancel_by_req_id[req_id] = cancel_event
            self._cancel_by_task_id[task_id] = cancel_event

        chunk_size = int(self._settings.get("chunk_size_kb", 64)) * 1024
        timeout_sec = int(self._settings.get("request_timeout_sec", 30))

        try:
            self._emit_progress(task_id, "connecting", 0, None, 0, f"Opening {url}")
            req = urllib.request.Request(url, headers={str(k): str(v) for k, v in headers.items()})
            parent_dir = os.path.dirname(os.path.abspath(output_path))
            if parent_dir:
                os.makedirs(parent_dir, exist_ok=True)

            downloaded = 0
            started = time.monotonic()
            last_report = started

            with urllib.request.urlopen(req, timeout=timeout_sec) as resp:
                content_len = resp.headers.get("Content-Length")
                total_bytes = int(content_len) if (content_len and content_len.isdigit()) else None

                with open(output_path, "wb") as out_file:
                    while True:
                        if cancel_event.is_set():
                            raise InterruptedError("Transfer cancelled by host")
                        chunk = resp.read(chunk_size)
                        if not chunk:
                            break
                        out_file.write(chunk)
                        downloaded += len(chunk)

                        now = time.monotonic()
                        if now - last_report >= 0.25:
                            elapsed = max(now - started, 1e-3)
                            speed = int(downloaded / elapsed)
                            self._emit_progress(task_id, "downloading", downloaded, total_bytes, speed)
                            last_report = now

            elapsed = max(time.monotonic() - started, 1e-3)
            self._emit_progress(
                task_id, "completed", downloaded, downloaded, int(downloaded / elapsed), "Done"
            )
            self._transport.send_result(
                req_id,
                {
                    "output_path": output_path,
                    "total_bytes": downloaded,
                    "title": os.path.basename(output_path),
                    "executor_plugin_id": PLUGIN_ID,
                },
            )
        except InterruptedError as exc:
            log_stderr(f"task {task_id} cancelled: {exc}")
            self._transport.send_error(req_id, ERR_REQUEST_CANCELLED, str(exc))
        except Exception as exc:  # noqa: BLE001
            log_stderr(f"task {task_id} failed: {exc}")
            self._transport.send_error(req_id, ERR_INTERNAL_ERROR, str(exc))
        finally:
            with self._lock:
                self._cancel_by_req_id.pop(req_id, None)
                self._cancel_by_task_id.pop(task_id, None)


def main() -> None:
    transport = JsonRpcTransport(sys.stdin.buffer, sys.stdout.buffer)
    server = SidecarServer(transport)
    server.serve_forever()


if __name__ == "__main__":
    main()
